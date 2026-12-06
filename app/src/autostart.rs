//! The session's autostart entry, behind the window's "Start at login" switch.

use std::fs;

use gtk4::glib;

use crate::APP_ID;

pub(crate) fn entry_path() -> std::path::PathBuf {
    glib::user_config_dir().join(format!("autostart/{APP_ID}.desktop"))
}

pub(crate) fn charge_entry_path() -> std::path::PathBuf {
    glib::user_config_dir().join(format!("autostart/{APP_ID}.charge.desktop"))
}

/// Names the binary rather than a path, so the entry survives a move between
/// install prefixes; `TryExec` lets the session skip it once Frameguin is gone,
/// which no uninstaller can do for a file in someone's home directory.
fn entry() -> String {
    entry_for("--tray", "Framework laptop controls in the tray")
}

fn entry_for(argument: &str, description: &str) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Frameguin\n\
         Comment={description}\n\
         TryExec=frameguin\n\
         Exec=frameguin {argument}\n\
         Icon={APP_ID}\n\
         Terminal=false\n\
         NoDisplay=true\n"
    )
}

pub(crate) fn migrate() {
    let path = entry_path();
    let old = entry().replace("--tray", "--gapplication-service");
    if fs::read_to_string(&path).is_ok_and(|contents| contents == old)
        && let Err(e) = glib::file_set_contents(path, entry().as_bytes())
    {
        eprintln!("Updating Frameguin autostart failed: {e}");
    }
}

pub(crate) fn set(enabled: bool) -> std::io::Result<()> {
    set_entry(entry_path(), enabled, &entry())
}

pub(crate) fn set_charge_watch(enabled: bool) -> std::io::Result<()> {
    set_entry(
        charge_entry_path(),
        enabled,
        &entry_for("--charge-watch", "Frameguin charging notifications"),
    )
}

fn set_entry(path: std::path::PathBuf, enabled: bool, contents: &str) -> std::io::Result<()> {
    if enabled {
        fs::create_dir_all(path.parent().unwrap())?;
        glib::file_set_contents(&path, contents.as_bytes()).map_err(std::io::Error::other)
    } else {
        match fs::remove_file(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}
