//! Open charging settings from the transition from battery to external power.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use frameguin_contract::{BatteryControl, BatteryFeature, DeviceError, PortsControl};
use frameguin_model::control::ports::powering;
use frameguin_modelview::ports::supply_label;
use gtk4::{gio, glib};

use crate::{autostart, daemon::Daemon};

pub(crate) const WATCH: &str = "sync-charge-watch";
const NOTIFICATION: &str = "charger-connected";
const UPOWER: &str = "org.freedesktop.UPower";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Power {
    on_battery: Option<bool>,
    revision: u64,
}

impl Power {
    fn update(mut self, on_battery: Option<bool>) -> (Self, bool) {
        let plugged = self.on_battery == Some(true) && on_battery == Some(false);
        if self.on_battery != on_battery {
            self.on_battery = on_battery;
            self.revision += 1;
        }
        (self, plugged)
    }
}

#[derive(Default)]
struct Watch {
    task: RefCell<Option<glib::JoinHandle<()>>>,
    power: Rc<Cell<Power>>,
}

impl Watch {
    fn sync(&self, app: &adw::Application, daemon: &Rc<Daemon>) {
        if !autostart::charge_entry_path().exists() {
            if let Some(task) = self.task.borrow_mut().take() {
                task.abort();
            }
            self.power.set(self.power.get().update(None).0);
            app.withdraw_notification(NOTIFICATION);
        } else if self.task.borrow().is_none() {
            let hold = app.hold();
            let (app, daemon, power) = (app.clone(), daemon.clone(), self.power.clone());
            let task = glib::spawn_future_local(async move {
                let _hold = hold;
                if let Err(e) = observe(app, daemon, power).await {
                    eprintln!("Watching for charger connections: {e}");
                }
            });
            self.task.replace(Some(task));
        }
    }
}

async fn observe(
    app: adw::Application,
    daemon: Rc<Daemon>,
    power: Rc<Cell<Power>>,
) -> Result<(), glib::Error> {
    let proxy = gio::DBusProxy::for_bus_future(
        gio::BusType::System,
        gio::DBusProxyFlags::GET_INVALIDATED_PROPERTIES,
        None,
        UPOWER,
        "/org/freedesktop/UPower",
        UPOWER,
    )
    .await?;
    let update = Rc::new(move |on_battery| {
        let previous = power.get();
        let (next, plugged) = previous.update(on_battery);
        if next == previous {
            return;
        }
        power.set(next);
        if next.on_battery != Some(false) {
            app.withdraw_notification(NOTIFICATION);
            return;
        }
        if plugged {
            let (app, daemon, power) = (app.clone(), daemon.clone(), power.clone());
            glib::spawn_future_local(async move {
                if let Err(e) = offer(&app, &daemon, &power, next).await {
                    eprintln!("Offering charging settings: {e}");
                }
            });
        }
    });
    update(on_battery(&proxy));
    let changed = update.clone();
    proxy.connect_local("g-properties-changed", false, move |args| {
        if let Ok(proxy) = args[0].get::<gio::DBusProxy>() {
            changed(on_battery(&proxy));
        }
        None
    });
    proxy.connect_notify_local(Some("g-name-owner"), move |proxy, _| {
        update(None);
        update(on_battery(proxy));
    });
    std::future::pending::<()>().await;
    Ok(())
}

fn on_battery(proxy: &gio::DBusProxy) -> Option<bool> {
    proxy.cached_property("OnBattery")?.get()
}

async fn offer(
    app: &adw::Application,
    daemon: &Daemon,
    power: &Cell<Power>,
    revision: Power,
) -> Result<(), DeviceError> {
    let bus = daemon.bus().await?;
    let features = bus.features().await?;
    if !(features.contains(&BatteryFeature::ChargeLimit)
        || features.contains(&BatteryFeature::ChargeCurrentLimit))
    {
        return Ok(());
    }
    let title = match bus.ports().await {
        Ok(ports) if powering(&ports).is_some() => {
            format!("Charger connected · {}", supply_label(&ports))
        }
        _ => "Charger connected".into(),
    };
    if power.get() != revision {
        return Ok(());
    }
    let notification = gio::Notification::new(&title);
    notification.set_body(Some("Review your charging settings in Frameguin."));
    notification.set_default_action("app.power");
    notification.add_button("Open Charging Settings", "app.power");
    app.send_notification(Some(NOTIFICATION), &notification);
    Ok(())
}

pub(crate) fn register(app: &adw::Application, daemon: &Rc<Daemon>) {
    let watch = Watch::default();
    let daemon = daemon.clone();
    app.add_action_entries([gio::ActionEntry::builder(WATCH)
        .activate(move |app: &adw::Application, _, _| watch.sync(app, &daemon))
        .build()]);
}

#[cfg(test)]
mod tests {
    use super::Power;

    #[test]
    fn only_a_new_connection_prompts_and_replug_invalidates_old_work() {
        let (initial, plugged) = Power::default().update(Some(false));
        assert!(!plugged);
        let (battery, plugged) = initial.update(Some(true));
        assert!(!plugged);
        let (first, plugged) = battery.update(Some(false));
        assert!(plugged);
        assert_eq!(first.update(Some(false)), (first, false));
        let (battery, _) = first.update(Some(true));
        let (second, plugged) = battery.update(Some(false));
        assert!(plugged);
        assert!(second != first);
        let (unknown, plugged) = second.update(None);
        assert!(!plugged);
        assert!(!unknown.update(Some(false)).1);
    }
}
