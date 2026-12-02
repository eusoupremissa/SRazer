use gio::glib::variant::{ObjectPath, ToVariant};
use gio::glib::{self, Variant};
use gio::prelude::*;
use std::collections::HashMap;

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const ITEM: &str = "/StatusNotifierItem";
const MENU: &str = "/MenuBar";

const INTERFACES: &str = r#"
<node>
  <interface name="org.kde.StatusNotifierItem">
    <property name="Category" type="s" access="read"/>
    <property name="Id" type="s" access="read"/>
    <property name="Title" type="s" access="read"/>
    <property name="Status" type="s" access="read"/>
    <property name="IconName" type="s" access="read"/>
    <property name="IconPixmap" type="a(iiay)" access="read"/>
    <property name="ItemIsMenu" type="b" access="read"/>
    <property name="Menu" type="o" access="read"/>
    <method name="Activate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
    <method name="SecondaryActivate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
    <method name="ContextMenu"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
  </interface>
  <interface name="com.canonical.dbusmenu">
    <property name="Version" type="u" access="read"/>
    <property name="TextDirection" type="s" access="read"/>
    <property name="Status" type="s" access="read"/>
    <property name="IconThemePath" type="as" access="read"/>
    <method name="GetLayout">
      <arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="as" direction="in"/>
      <arg type="u" direction="out"/><arg type="(ia{sv}av)" direction="out"/>
    </method>
    <method name="GetGroupProperties">
      <arg type="ai" direction="in"/><arg type="as" direction="in"/><arg type="a(ia{sv})" direction="out"/>
    </method>
    <method name="GetProperty">
      <arg type="i" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="out"/>
    </method>
    <method name="Event">
      <arg type="i" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="in"/><arg type="u" direction="in"/>
    </method>
    <method name="EventGroup"><arg type="a(isvu)" direction="in"/><arg type="ai" direction="out"/></method>
    <method name="AboutToShow"><arg type="i" direction="in"/><arg type="b" direction="out"/></method>
    <method name="AboutToShowGroup"><arg type="ai" direction="in"/><arg type="ai" direction="out"/><arg type="ai" direction="out"/></method>
  </interface>
</node>
"#;

pub struct Tray {
    connection: gio::DBusConnection,
    registrations: Vec<gio::RegistrationId>,
    unwatch: Option<Box<dyn FnOnce()>>,
}

impl Tray {
    /// Registers a StatusNotifier icon and its static menu on the application session bus.
    pub fn start(app: &gio::Application) -> Option<Self> {
        let connection = app.dbus_connection()?;
        let node = gio::DBusNodeInfo::for_xml(INTERFACES).ok()?;
        let icon = tray_pixmap();
        let weak = app.downgrade();
        let item = connection
            .register_object(ITEM, &node.lookup_interface("org.kde.StatusNotifierItem")?)
            .property(move |_, _, _, _, property| match property {
                "Category" => "Hardware".to_variant(),
                "Id" => "srazer".to_variant(),
                "Title" => "SRazer".to_variant(),
                "Status" => "Active".to_variant(),
                "IconName" => "".to_variant(),
                "IconPixmap" => icon.clone(),
                "ItemIsMenu" => false.to_variant(),
                "Menu" => ObjectPath::try_from(MENU)
                    .expect("valid menu object path")
                    .to_variant(),
                _ => "".to_variant(),
            })
            .method_call(move |_, _, _, _, method, _, invocation| {
                invocation.return_value(None);
                if matches!(method, "Activate" | "SecondaryActivate") {
                    if let Some(app) = weak.upgrade() {
                        app.activate();
                    }
                }
            })
            .build()
            .ok()?;
        let weak = app.downgrade();
        let menu = connection
            .register_object(MENU, &node.lookup_interface("com.canonical.dbusmenu")?)
            .property(|_, _, _, _, property| match property {
                "Version" => 3_u32.to_variant(),
                "Status" => "normal".to_variant(),
                "TextDirection" => "ltr".to_variant(),
                "IconThemePath" => Vec::<String>::new().to_variant(),
                _ => "".to_variant(),
            })
            .method_call(move |_, _, _, _, method, input, invocation| {
                menu_call(&weak, method, &input, invocation);
            })
            .build();
        let Ok(menu) = menu else {
            let _ = connection.unregister_object(item);
            return None;
        };
        let watch = gio::bus_watch_name_on_connection(
            &connection,
            WATCHER,
            gio::BusNameWatcherFlags::NONE,
            |connection, _, owner| {
                let owner = owner.to_owned();
                glib::MainContext::default().spawn_local(async move {
                    let _ = connection
                        .call_future(
                            Some(&owner),
                            "/StatusNotifierWatcher",
                            WATCHER,
                            "RegisterStatusNotifierItem",
                            Some(&(ITEM,).to_variant()),
                            None,
                            gio::DBusCallFlags::NONE,
                            3_000,
                        )
                        .await;
                });
            },
            |_, _| {},
        );
        Some(Self {
            connection,
            registrations: vec![item, menu],
            unwatch: Some(Box::new(move || gio::bus_unwatch_name(watch))),
        })
    }
}

impl Drop for Tray {
    /// Releases the exported objects when the daemon closes.
    fn drop(&mut self) {
        if let Some(unwatch) = self.unwatch.take() {
            unwatch();
        }
        for registration in self.registrations.drain(..) {
            let _ = self.connection.unregister_object(registration);
        }
    }
}

/// Returns the localizable properties for the two actions.
fn properties(id: i32) -> HashMap<String, Variant> {
    match id {
        1 => HashMap::from([("label".into(), "Abrir SRazer".to_variant())]),
        2 => HashMap::from([("label".into(), "Encerrar SRazer".to_variant())]),
        _ => HashMap::from([("children-display".into(), "submenu".to_variant())]),
    }
}

/// Encodes DBusMenu's recursive tuple with variant-wrapped children.
fn layout(id: i32, depth: i32) -> (i32, HashMap<String, Variant>, Vec<Variant>) {
    let children = if id == 0 && depth != 0 {
        [1, 2].map(|id| layout(id, 0).to_variant()).to_vec()
    } else {
        Vec::new()
    };
    (id, properties(id), children)
}

/// Executes an action after acknowledging the menu request to the desktop shell.
fn action(app: &glib::WeakRef<gio::Application>, id: i32, event: &str) {
    if event != "clicked" {
        return;
    }
    if let Some(app) = app.upgrade() {
        match id {
            1 => app.activate(),
            2 => app.quit(),
            _ => {}
        }
    }
}

/// Handles the menu queries used by GNOME's AppIndicator and KDE's tray.
fn menu_call(
    app: &glib::WeakRef<gio::Application>,
    method: &str,
    input: &Variant,
    invocation: gio::DBusMethodInvocation,
) {
    let response = match method {
        "GetLayout" => {
            let (id, depth, _) = input
                .get::<(i32, i32, Vec<String>)>()
                .expect("D-Bus validated the signature");
            (1_u32, layout(id, depth)).to_variant()
        }
        "GetGroupProperties" => {
            let (ids, _) = input
                .get::<(Vec<i32>, Vec<String>)>()
                .expect("D-Bus validated the signature");
            let groups: Vec<_> = ids
                .into_iter()
                .filter(|id| (0..=2).contains(id))
                .map(|id| (id, properties(id)))
                .collect();
            (groups,).to_variant()
        }
        "GetProperty" => {
            let (id, key) = input
                .get::<(i32, String)>()
                .expect("D-Bus validated the signature");
            (properties(id)
                .remove(&key)
                .unwrap_or_else(|| "".to_variant()),)
                .to_variant()
        }
        "AboutToShow" => (false,).to_variant(),
        "AboutToShowGroup" => (Vec::<i32>::new(), Vec::<i32>::new()).to_variant(),
        "Event" => {
            let (id, event, _, _) = input
                .get::<(i32, String, Variant, u32)>()
                .expect("D-Bus validated the signature");
            invocation.return_value(None);
            action(app, id, &event);
            return;
        }
        "EventGroup" => {
            let (events,) = input
                .get::<(Vec<(i32, String, Variant, u32)>,)>()
                .expect("D-Bus validated the signature");
            invocation.return_value(Some(&(Vec::<i32>::new(),).to_variant()));
            for (id, event, _, _) in events {
                action(app, id, &event);
            }
            return;
        }
        _ => {
            invocation.return_dbus_error(
                "org.freedesktop.DBus.Error.UnknownMethod",
                "Método desconhecido.",
            );
            return;
        }
    };
    invocation.return_value(Some(&response));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ensures the tray menu uses the declared recursive D-Bus type and stable action IDs.
    #[test]
    fn emits_valid_layout() {
        let root = layout(0, -1).to_variant();
        assert_eq!(root.type_().as_str(), "(ia{sv}av)");
        let (id, _, children) = layout(0, -1);
        assert_eq!(id, 0);
        assert_eq!(
            children
                .iter()
                .map(|child| child.child_get::<i32>(0))
                .collect::<Vec<_>>(),
            [1, 2]
        );
        assert!(layout(0, 0).2.is_empty());
    }
}

fn tray_pixmap() -> Variant {
    [
        (22, include_bytes!("../assets/tray-22.rgba").as_slice()),
        (44, include_bytes!("../assets/tray-44.rgba").as_slice()),
    ]
    .map(|(side, rgba)| {
        let argb: Vec<u8> = rgba.chunks_exact(4)
            .flat_map(|pixel| [pixel[3], pixel[0], pixel[1], pixel[2]])
            .collect();
        (side, side, argb)
    })
    .to_vec()
    .to_variant()
}

#[cfg(test)]
mod pixmap_tests {
    use super::*;

    #[test]
    fn exports_argb_at_both_tray_scales() {
        let variant = tray_pixmap();
        assert_eq!(variant.type_().as_str(), "a(iiay)");
        let images: Vec<(i32, i32, Vec<u8>)> = variant.get().unwrap();
        for (width, height, data) in images {
            assert_eq!(data.len(), (width * height * 4) as usize);
            assert!(data.chunks_exact(4).any(|pixel| pixel[0] != 0));
        }
    }
}
