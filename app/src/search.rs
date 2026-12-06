//! Static destinations in the GNOME overview, exported on the app's session bus.

use std::collections::BTreeMap;

use adw::prelude::*;
use gtk4::{gio, glib};

use crate::report::{parts, status};

pub(crate) const CHARGER: &str = "charger";
pub(crate) const BATTERY: &str = "battery";

const INTERFACE: &str = "org.gnome.Shell.SearchProvider2";
const XML: &str = r#"
<node>
  <interface name="org.gnome.Shell.SearchProvider2">
    <method name="GetInitialResultSet">
      <arg type="as" direction="in"/>
      <arg type="as" direction="out"/>
    </method>
    <method name="GetSubsearchResultSet">
      <arg type="as" direction="in"/>
      <arg type="as" direction="in"/>
      <arg type="as" direction="out"/>
    </method>
    <method name="GetResultMetas">
      <arg type="as" direction="in"/>
      <arg type="aa{sv}" direction="out"/>
    </method>
    <method name="ActivateResult">
      <arg type="s" direction="in"/>
      <arg type="as" direction="in"/>
      <arg type="u" direction="in"/>
    </method>
    <method name="LaunchSearch">
      <arg type="as" direction="in"/>
      <arg type="u" direction="in"/>
    </method>
  </interface>
</node>
"#;

mod imp {
    use std::cell::RefCell;

    use adw::subclass::prelude::*;
    use glib::prelude::Cast;
    use gtk4::{gio, glib};

    #[derive(Default)]
    pub struct Application {
        search_provider: RefCell<Option<gio::RegistrationId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Application {
        const NAME: &'static str = "FrameguinApplication";
        type Type = super::Application;
        type ParentType = adw::Application;
    }

    impl ObjectImpl for Application {}
    impl GtkApplicationImpl for Application {}
    impl AdwApplicationImpl for Application {}

    impl ApplicationImpl for Application {
        fn dbus_register(
            &self,
            connection: &gio::DBusConnection,
            object_path: &str,
        ) -> Result<(), glib::Error> {
            self.parent_dbus_register(connection, object_path)?;
            // The first Shell query can arrive as soon as the bus name is acquired.
            let registration = super::register(
                self.obj().upcast_ref(),
                connection,
                &format!("{object_path}/SearchProvider"),
            )?;
            self.search_provider.replace(Some(registration));
            Ok(())
        }

        fn dbus_unregister(&self, connection: &gio::DBusConnection, object_path: &str) {
            if let Some(registration) = self.search_provider.take() {
                let _ = connection.unregister_object(registration);
            }
            self.parent_dbus_unregister(connection, object_path);
        }
    }
}

glib::wrapper! {
    pub struct Application(ObjectSubclass<imp::Application>)
        @extends adw::Application, gtk4::Application, gio::Application,
        @implements gio::ActionGroup, gio::ActionMap;
}

pub(crate) fn application() -> adw::Application {
    glib::Object::builder::<Application>()
        .property("application-id", crate::APP_ID)
        .property("flags", gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build()
        .upcast()
}

struct Destination {
    action: &'static str,
    title: &'static str,
    icon: &'static str,
    keywords: &'static str,
}

const DESTINATIONS: [Destination; 3] = [
    Destination {
        action: CHARGER,
        title: "USB-C Charger",
        icon: "ac-adapter-symbolic",
        keywords: "charger chargeur usb-c port power alimentation câble cable",
    },
    Destination {
        action: BATTERY,
        title: "Battery",
        icon: "battery-symbolic",
        keywords: "battery batterie charge seuil limit limite",
    },
    Destination {
        action: parts::ACTION,
        title: "Framework Hardware",
        icon: "computer-symbolic",
        keywords: "hardware matériel materiel parts composants firmware bios",
    },
];

pub(crate) fn report_action(
    action: &'static str,
    target: status::Target,
) -> gio::ActionEntry<adw::Application> {
    gio::ActionEntry::builder(action)
        .activate(move |app: &adw::Application, _, _| {
            app.activate_action(status::ACTION, Some(&status::target(Some(target))));
        })
        .build()
}

fn find(id: &str) -> Option<&'static Destination> {
    DESTINATIONS
        .iter()
        .find(|destination| destination.action == id)
}

fn matches(terms: &[String], previous: Option<&[String]>) -> Vec<&'static str> {
    let terms = terms
        .iter()
        .map(|term| term.to_lowercase())
        .collect::<Vec<_>>();
    if terms.is_empty() {
        return Vec::new();
    }
    DESTINATIONS
        .iter()
        .filter(|destination| {
            previous.is_none_or(|ids| ids.iter().any(|id| id == destination.action))
                && terms.iter().all(|term| {
                    destination
                        .keywords
                        .split_whitespace()
                        .chain(["frameguin", "framework"])
                        .any(|keyword| keyword.starts_with(term))
                })
        })
        .map(|destination| destination.action)
        .collect()
}

fn metas(ids: &[String]) -> Vec<BTreeMap<&'static str, glib::Variant>> {
    ids.iter()
        .filter_map(|id| find(id))
        .map(|destination| {
            let mut meta = BTreeMap::from([
                ("id", destination.action.to_variant()),
                ("name", destination.title.to_variant()),
            ]);
            if let Some(icon) = gio::ThemedIcon::new(destination.icon).serialize() {
                meta.insert("icon", icon);
            }
            meta
        })
        .collect()
}

fn activate_result(app: &adw::Application, action: &str) {
    let report = if action == parts::ACTION {
        parts::ACTION
    } else {
        status::ACTION
    };
    // SearchProvider2 supplies a timestamp. The launcher can supply a Wayland token.
    if let Some(window) = app
        .windows()
        .into_iter()
        .find(|window| window.widget_name() == report)
    {
        crate::prepare_to_present(window.upcast_ref());
    }
    app.activate_action(action, None);
}

fn register(
    app: &adw::Application,
    connection: &gio::DBusConnection,
    path: &str,
) -> Result<gio::RegistrationId, glib::Error> {
    let interface = gio::DBusNodeInfo::for_xml(XML)?
        .lookup_interface(INTERFACE)
        .expect("search provider interface");
    let app = app.downgrade();
    connection
        .register_object(path, &interface)
        .method_call(move |_, _, _, _, method, parameters, invocation| {
            let Some(app) = app.upgrade() else {
                invocation.return_dbus_error("org.freedesktop.DBus.Error.Failed", "App is closing");
                return;
            };
            let reply = match method {
                "GetInitialResultSet" => {
                    let terms = parameters.child_get::<Vec<String>>(0);
                    (matches(&terms, None),).to_variant()
                }
                "GetSubsearchResultSet" => {
                    let previous = parameters.child_get::<Vec<String>>(0);
                    let terms = parameters.child_get::<Vec<String>>(1);
                    (matches(&terms, Some(&previous)),).to_variant()
                }
                "GetResultMetas" => {
                    let ids = parameters.child_get::<Vec<String>>(0);
                    (metas(&ids),).to_variant()
                }
                "ActivateResult" => {
                    let id = parameters.child_get::<String>(0);
                    let Some(destination) = find(&id) else {
                        invocation.return_dbus_error(
                            "org.freedesktop.DBus.Error.InvalidArgs",
                            "Unknown Frameguin search result",
                        );
                        return;
                    };
                    activate_result(&app, destination.action);
                    ().to_variant()
                }
                "LaunchSearch" => {
                    let terms = parameters.child_get::<Vec<String>>(0);
                    if let Some(action) = matches(&terms, None).first() {
                        activate_result(&app, action);
                    } else {
                        app.activate();
                    }
                    ().to_variant()
                }
                _ => unreachable!("GDBus validates calls against the interface"),
            };
            invocation.return_value(Some(&reply));
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::{BATTERY, CHARGER, matches, metas, parts};

    #[test]
    fn search_matches_both_languages_and_refines_previous_results() {
        assert_eq!(matches(&["Chargeur".into()], None), [CHARGER]);
        assert_eq!(matches(&["USB-C".into(), "char".into()], None), [CHARGER]);
        assert_eq!(matches(&["batterie".into()], None), [BATTERY]);
        assert_eq!(matches(&["matériel".into()], None), [parts::ACTION]);
        assert!(matches(&["écran".into()], None).is_empty());
        assert!(matches(&["chargeur".into()], Some(&[BATTERY.into()])).is_empty());
    }

    #[test]
    fn metadata_keeps_result_order_and_dbus_types() {
        use adw::prelude::*;

        let metas = metas(&[BATTERY.into(), CHARGER.into()]);
        assert_eq!(metas[0]["id"].str(), Some(BATTERY));
        assert_eq!(metas[1]["id"].str(), Some(CHARGER));
        assert_eq!((metas,).to_variant().type_().as_str(), "(aa{sv})");
    }
}
