//! The Preferences dialog: the rows about the app rather than the hardware,
//! opened from the main window's `win.preferences` action, and their writes.

use std::rc::Rc;

use adw::prelude::*;
use frameguin_contract::DeviceError;
use frameguin_wire::from_bus_error;
use gtk4::gio;

use super::Ui;
use crate::dangerous::Dangerous;
use crate::synced::{connect_switch, show_switch};
use crate::{autostart, charge_prompt, failure};

pub(super) const ACTION: &str = "preferences";

/// Read off the row rather than spelled again, because a message naming a
/// row by a title it no longer has is worse than a vaguer one.
fn setting(row: &adw::SwitchRow) -> String {
    format!("Setting “{}”", row.title())
}

/// Kept for the window's life rather than built per open, its rows being
/// read and connected once with the window.
pub(super) struct Group {
    dialog: adw::PreferencesDialog,
    autostart: adw::SwitchRow,
    charge_prompt: adw::SwitchRow,
    /// The daemon's restore switch, which is no control: it belongs to no
    /// device and is set through the root interface.
    restore: adw::SwitchRow,
    dangerous: adw::SwitchRow,
}

impl Group {
    pub(super) fn build(allowed: &Dangerous) -> Self {
        let autostart_row = adw::SwitchRow::builder()
            .title("Start at login")
            .subtitle("Show only the tray icon until opened")
            .active(autostart::entry_path().exists())
            .build();
        let restore = adw::SwitchRow::builder()
            .title("Restore settings")
            .subtitle("Put back what was set here after a restart or a resume")
            .sensitive(false)
            .build();
        let charge_prompt = adw::SwitchRow::builder()
            .title("Offer charge settings when plugged in")
            .subtitle("Show a notification with a shortcut to charging settings")
            .active(autostart::charge_entry_path().exists())
            .build();
        let group = adw::PreferencesGroup::new();
        group.add(&autostart_row);
        group.add(&charge_prompt);
        group.add(&restore);
        let dangerous = adw::SwitchRow::builder()
            .title("Allow potentially dangerous actions")
            .subtitle("Turning off an LED, a USB-C port or the input deck")
            .active(allowed.allowed())
            .build();
        let safety = adw::PreferencesGroup::new();
        safety.add(&dangerous);
        let page = adw::PreferencesPage::new();
        page.add(&group);
        page.add(&safety);
        let dialog = adw::PreferencesDialog::new();
        dialog.add(&page);
        Self {
            dialog,
            autostart: autostart_row,
            charge_prompt,
            restore,
            dangerous,
        }
    }

    pub(super) fn set_tray_available(&self, available: bool) {
        show_tray_availability(&self.autostart, available);
    }

    /// Where a row's failure is told: the dialog is drawn over the window's
    /// own toasts.
    fn toast_error(&self, attempt: &str, error: impl Into<DeviceError>) {
        self.dialog.add_toast(failure::toast(attempt, error));
    }

    /// Registers the action that opens the dialog, and the writes of the
    /// rows that need no daemon.
    pub(super) fn attach(
        &self,
        app: &adw::Application,
        window: &adw::ApplicationWindow,
        allowed: &Rc<Dangerous>,
    ) {
        let dialog = self.dialog.clone();
        let open = gio::ActionEntry::builder(ACTION)
            .activate(move |window: &adw::ApplicationWindow, _, _| {
                dialog.present(Some(window));
            })
            .build();
        window.add_action_entries([open]);
        app.set_accels_for_action(&format!("win.{ACTION}"), &["<Control>comma"]);

        let dialog = self.dialog.clone();
        let window = window.downgrade();
        self.autostart.connect_active_notify(move |row| {
            if let Err(e) = autostart::set(row.is_active()) {
                dialog.add_toast(failure::toast(&setting(row), e));
            } else if let Some(window) = window.upgrade() {
                show_tray_availability(row, window.hides_on_close());
            }
        });

        let dialog = self.dialog.clone();
        let app = app.downgrade();
        self.charge_prompt.connect_active_notify(move |row| {
            let enabled = row.is_active();
            if enabled == autostart::charge_entry_path().exists() {
                return;
            }
            match autostart::set_charge_watch(enabled) {
                Ok(()) => {
                    if let Some(app) = app.upgrade() {
                        app.activate_action(charge_prompt::WATCH, None);
                    }
                }
                Err(e) => {
                    dialog.add_toast(failure::toast(&setting(row), e));
                    row.set_active(autostart::charge_entry_path().exists());
                }
            }
        });

        let (dialog, allowed) = (self.dialog.clone(), allowed.clone());
        self.dangerous.connect_active_notify(move |row| {
            if let Err(e) = allowed.set(row.is_active()) {
                dialog.add_toast(failure::toast(&setting(row), e));
            }
        });
    }

    /// Read once, with the first fill: outside debugging, this switch is the
    /// only writer.
    pub(super) async fn load(&self, ui: &Ui) {
        let enabled = async {
            let bus = ui.daemon.bus().await?;
            bus.frameguin.get_restore().await.map_err(from_bus_error)
        };
        match enabled.await {
            Ok(enabled) => show_switch(&ui.guard, &self.restore, enabled),
            Err(e) => ui.toast_error(&format!("Reading “{}”", self.restore.title()), e),
        }
    }

    /// A refused write leaves the switch claiming a setting will be there
    /// after a restart, and its prior value is the negation.
    pub(super) fn connect(&self, ui: &Rc<Ui>) {
        connect_switch(
            &ui.guard,
            ui,
            &ui.daemon,
            &self.restore,
            |ui, daemon, enabled| async move {
                let written = async {
                    let bus = daemon.bus().await?;
                    bus.frameguin
                        .set_restore(enabled)
                        .await
                        .map_err(from_bus_error)
                };
                if let Err(e) = written.await {
                    let group = &ui.preferences;
                    group.toast_error(&setting(&group.restore), e);
                    show_switch(&ui.guard, &group.restore, !enabled);
                }
            },
        );
    }
}

fn show_tray_availability(row: &adw::SwitchRow, available: bool) {
    row.set_subtitle(if available {
        "Show only the tray icon until opened"
    } else {
        "A system tray is required for tray-only startup"
    });
    row.set_sensitive(available || row.is_active());
}
