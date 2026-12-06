//! GTK4/libadwaita front-end for Framework laptop controls.
//!
//! Everything it knows of the hardware, the board's name included, comes
//! from the frameguin daemon on the system bus.

mod about;
mod autostart;
mod charge_prompt;
mod daemon;
mod dangerous;
mod failure;
mod mapped;
mod reading;
mod report;
mod search;
mod synced;
mod tray;
mod window;

use std::cell::RefCell;
use std::ops::ControlFlow;
use std::rc::Rc;

use adw::prelude::*;
use frameguin_modelview::rows::Custom;
use gtk4::gio;
use gtk4::glib;

use crate::daemon::Daemon;
use crate::dangerous::Dangerous;
use crate::failure::Notifier;
use crate::reading::Feed;
use crate::report::status::Target;
use crate::tray::{TrayEvent, TrayIcon, refresh_tray};
use crate::window::{Sink, TabKind, Ui, build_window};

const APP_ID: &str = "io.github.valeronm.Frameguin";
const APP_NAME: &str = "Frameguin";

/// Window and tray state shared by GUI and tray activation.
struct AppState {
    window: RefCell<Option<(adw::ApplicationWindow, Rc<Ui>)>>,
    tray: RefCell<Option<ksni::blocking::Handle<TrayIcon>>>,
    daemon: Rc<Daemon>,
    /// Here rather than on either window: the Readings window can be open with
    /// no main window built, and the main window outlives it.
    feed: Rc<Feed>,
    dangerous: Rc<Dangerous>,
}

impl AppState {
    fn new() -> Self {
        let daemon = Rc::new(Daemon::default());
        Self {
            window: RefCell::default(),
            tray: RefCell::default(),
            feed: Rc::new(Feed::new(daemon.clone())),
            daemon,
            dangerous: Rc::new(Dangerous::load()),
        }
    }

    fn window_for(&self, app: &adw::Application) -> (adw::ApplicationWindow, Rc<Ui>) {
        let mut slot = self.window.borrow_mut();
        slot.get_or_insert_with(|| {
            build_window(
                app,
                self.tray.borrow().clone(),
                self.daemon.clone(),
                self.feed.clone(),
                self.dangerous.clone(),
            )
        })
        .clone()
    }

    fn shown_ui(&self) -> Option<Rc<Ui>> {
        self.window
            .borrow()
            .as_ref()
            .filter(|(window, _)| window.is_visible())
            .map(|(_, ui)| ui.clone())
    }
}

// GNOME grants focus to a newly mapped window when the caller provides no token.
fn prepare_to_present(window: &gtk4::Window) {
    window.unminimize();
    if window.is_visible() && !window.is_active() {
        window.set_visible(false);
    }
}

fn setup_tray(app: &adw::Application, state: Rc<AppState>) {
    use ksni::blocking::TrayMethods;

    if state.tray.borrow().is_some() {
        return;
    }
    let (tx, rx) = async_channel::unbounded();
    let handle = match TrayIcon::new(tx).spawn() {
        Ok(handle) => handle,
        Err(e) => {
            eprintln!("tray icon unavailable: {e}");
            return;
        }
    };
    *state.tray.borrow_mut() = Some(handle.clone());
    if let Some((window, ui)) = state.window.borrow().as_ref() {
        window.set_hide_on_close(true);
        ui.set_tray(Some(handle.clone()));
    }

    let hold = app.hold();
    let app = app.clone();
    glib::spawn_future_local(async move {
        let _hold = hold;
        let notifier = Notifier::new(app.clone());
        // Populate the menu right away: in tray-only mode (autostart) nothing
        // else detects the controls until the window is first opened, which
        // would leave the menu at Open/Quit.
        refresh_tray(&handle, &state.daemon).await;
        while let Ok(event) = rx.recv().await {
            // The sink is resolved once, so the fallback is stated in one
            // place however many presets the menu grows.
            let shown = state.shown_ui();
            let sink = |action| {
                shown.as_deref().map_or(
                    Sink::Tray {
                        handle: &handle,
                        notifier: &notifier,
                        action,
                    },
                    Sink::Window,
                )
            };
            // The controls are asked for per write rather than held from
            // startup, and only by the arms that write: `Daemon` keeps them
            // once it has them, so a write costs a borrow and no handshake —
            // and a session whose first dial failed pays the dial again only
            // for a click that needs it, never for Show or Quit.
            match event {
                TrayEvent::Show => {
                    let window = state.window_for(&app).0;
                    prepare_to_present(window.upcast_ref());
                    window.present();
                }
                // Tray presets call the shared write rather than writing by
                // moving the widget: a widget already showing the requested
                // value emits no change, and the click would be swallowed.
                TrayEvent::SetChargeLimit(percent) => {
                    if let Ok(controls) = state.daemon.controls().await
                        && let Some(control) = &controls.battery
                    {
                        window::battery::apply_charge_limit(
                            sink("app.power"),
                            control,
                            percent,
                            Custom::Rederive,
                        )
                        .await;
                    }
                }
                TrayEvent::Refresh => refresh_tray(&handle, &state.daemon).await,
                TrayEvent::SetChargeSpeed(limit) => {
                    if let Ok(controls) = state.daemon.controls().await
                        && let Some(control) = &controls.battery
                    {
                        window::battery::apply_charge_speed(
                            sink("app.power"),
                            control,
                            limit,
                            Custom::Rederive,
                        )
                        .await;
                    }
                }
                TrayEvent::SetTouchscreen(enabled) => {
                    if let Ok(controls) = state.daemon.controls().await
                        && let Some(control) = &controls.touchscreen
                    {
                        window::touchscreen::apply(sink("app.input"), control, enabled).await;
                    }
                }
                TrayEvent::ShowBattery => app.activate_action(search::BATTERY, None),
                TrayEvent::ShowCharger => app.activate_action(search::CHARGER, None),
                TrayEvent::Quit => app.quit(),
                TrayEvent::Stopped => break,
            }
        }
        state.tray.borrow_mut().take();
        let main = state.window.borrow().clone();
        if let Some((window, ui)) = main {
            ui.set_tray(None);
            window.set_hide_on_close(false);
            if !window.is_visible() {
                window.close();
            }
        }
    });
}

fn command_options(app: &adw::Application) {
    app.add_main_option(
        "desktop-service",
        glib::Char::from(0),
        glib::OptionFlags::HIDDEN,
        glib::OptionArg::None,
        "Export desktop actions and search results on the session bus",
        None,
    );
    for (flag, help) in [
        (search::CHARGER, "Open the USB-C charger report"),
        (search::BATTERY, "Open the battery report"),
        ("tray", "Start only the tray icon"),
        (
            "charge-watch",
            "Watch for a charger if charging notifications are enabled",
        ),
    ] {
        app.add_main_option(
            flag,
            glib::Char::from(0),
            glib::OptionFlags::NONE,
            glib::OptionArg::None,
            help,
            None,
        );
    }

    app.add_main_option(
        "version",
        b'V'.into(),
        glib::OptionFlags::NONE,
        glib::OptionArg::None,
        "Print the version",
        None,
    );
    // The About window's report, for the no-display and window-won't-open
    // cases that produce bug reports in the first place.
    app.add_main_option(
        "debug-info",
        glib::Char::from(0),
        glib::OptionFlags::NONE,
        glib::OptionArg::None,
        "Print a hardware report",
        None,
    );
    app.connect_handle_local_options(|app, options| {
        if options.contains("desktop-service") {
            app.set_flags(app.flags() | gio::ApplicationFlags::IS_SERVICE);
        }
        let report = if options.contains("version") {
            format!("frameguin {}\n", frameguin_wire::version())
        } else if options.contains("debug-info") {
            glib::MainContext::default().block_on(about::debug_info())
        } else {
            return ControlFlow::Continue(());
        };
        print!("{report}");
        ControlFlow::Break(glib::ExitCode::SUCCESS)
    });
}

fn main() -> glib::ExitCode {
    let app = search::application();
    command_options(&app);

    // Built before the actions rather than beside the handlers below: the
    // reports' actions need the daemon handle, the feed and the
    // dangerous-actions switch it holds.
    let state = Rc::new(AppState::new());
    charge_prompt::register(&app, &state.daemon);

    app.add_action_entries(report::actions(
        &state.daemon,
        &state.feed,
        &state.dangerous,
    ));
    app.add_action_entries([
        search::report_action(search::CHARGER, Target::Charger),
        search::report_action(search::BATTERY, Target::Battery),
        gio::ActionEntry::builder("about")
            .activate(|app: &adw::Application, _, _| about::show(app.active_window().as_ref()))
            .build(),
        gio::ActionEntry::builder("quit")
            .activate(|app: &adw::Application, _, _| app.quit())
            .build(),
    ]);
    for (action, tab) in [("power", TabKind::Power), ("input", TabKind::Input)] {
        let state = state.clone();
        app.add_action_entries([gio::ActionEntry::builder(action)
            .activate(move |app: &adw::Application, _, _| {
                let (window, ui) = state.window_for(app);
                ui.show_tab(tab);
                window.present();
            })
            .build()]);
    }

    app.connect_startup(|_| report::status::style());
    let command_state = state.clone();
    app.connect_command_line(move |app, command| {
        if command.arguments().len() > 1 {
            eprintln!("Frameguin does not take positional arguments.");
            return glib::ExitCode::FAILURE;
        }
        let options = command.options_dict();
        let charge_watch = options.contains("charge-watch");
        if charge_watch {
            app.activate_action(charge_prompt::WATCH, None);
        }
        if options.contains("tray") {
            autostart::migrate();
            setup_tray(app, command_state.clone());
        } else if let Some(action) = [search::CHARGER, search::BATTERY]
            .into_iter()
            .find(|name| options.contains(name))
        {
            app.activate_action(action, None);
        } else if !charge_watch {
            app.activate();
        }
        glib::ExitCode::SUCCESS
    });
    let removed_state = state.clone();
    app.connect_window_removed(move |_, removed| {
        let mut slot = removed_state.window.borrow_mut();
        if slot
            .as_ref()
            .is_some_and(|(window, _)| window.upcast_ref::<gtk4::Window>() == removed)
        {
            slot.take();
        }
    });
    app.connect_activate(move |app| {
        autostart::migrate();
        app.activate_action(charge_prompt::WATCH, None);
        setup_tray(app, state.clone());
        state.window_for(app).0.present();
    });
    let mut args: Vec<_> = std::env::args().collect();
    // The old generated login entry used GIO's service flag for tray-only startup.
    if let [_, flag] = args.as_mut_slice()
        && flag == "--gapplication-service"
    {
        *flag = "--tray".into();
    }
    app.run_with_args(&args)
}
