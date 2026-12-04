use gio::glib::{KeyFile, KeyFileFlags};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const GROUP: &str = "Desktop Entry";
const OWNER: &str = "X-SRazer-Managed";

/// Resolves the current desktop user's autostart directory.
fn location() -> io::Result<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .filter(|path| path.is_absolute())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "Diretório de configuração indisponível.",
            )
        })?;
    Ok(base.join("autostart/io.github.eusoupremissa.SRazer.desktop"))
}

/// Reads the current launcher and rejects an unrelated file at the same path.
fn managed(path: &Path) -> io::Result<Option<KeyFile>> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
        Ok(metadata) if metadata.is_file() => {}
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Já existe outro iniciador nesse caminho.",
            ));
        }
    }
    let entry = KeyFile::new();
    entry
        .load_from_file(path, KeyFileFlags::NONE)
        .map_err(io::Error::other)?;
    if entry.boolean(GROUP, OWNER).unwrap_or(false) {
        Ok(Some(entry))
    } else {
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Já existe outro iniciador nesse caminho.",
        ))
    }
}

/// Reports whether the user's SRazer launcher is installed.
pub fn enabled() -> io::Result<bool> {
    Ok(managed(&location()?)?.is_some_and(|entry| {
        !entry.boolean(GROUP, "Hidden").unwrap_or(false)
            && entry
                .boolean(GROUP, "X-GNOME-Autostart-enabled")
                .unwrap_or(true)
    }))
}

/// Creates or removes only the desktop entry owned by SRazer.
pub fn set_enabled(enable: bool) -> io::Result<()> {
    let path = location()?;
    let already = managed(&path)?.is_some();
    if !enable {
        return if already {
            fs::remove_file(path)
        } else {
            Ok(())
        };
    }
    save(&path, &desktop_entry(&launcher_path()?, None, false)?)
}

fn launcher_path() -> io::Result<PathBuf> {
    if let Some(path) = std::env::var_os("APPIMAGE").map(PathBuf::from)
        .filter(|path| path.is_absolute() && path.is_file())
    {
        return Ok(path);
    }
    std::env::current_exe()
}

/// Associates the open window with the menu launcher and taskbar icon.
pub fn register_window_icon() -> io::Result<()> {
    let data = gio::glib::user_data_dir();
    let entry = data.join("applications/io.github.eusoupremissa.SRazer.desktop");
    let previous = managed(&entry)?;
    if launcher_path()? == Path::new("/usr/bin/srazer")
        && Path::new("/usr/share/applications/io.github.eusoupremissa.SRazer.desktop").is_file()
    {
        if previous.is_some() {
            fs::remove_file(entry)?;
        }
        return Ok(());
    }
    let icon = data.join("srazer/srazer.png");
    fs::create_dir_all(icon.parent().unwrap())?;
    fs::write(&icon, include_bytes!("../assets/srazer.png"))?;
    let no_display = previous.as_ref().is_some_and(|entry| entry.boolean(GROUP, "NoDisplay").unwrap_or(false));
    save(&entry, &desktop_entry(&launcher_path()?, Some(&icon), no_display)?)
}

fn save(path: &Path, contents: &str) -> io::Result<()> {
    let directory = path.parent().expect("autostart path has a parent");
    fs::create_dir_all(directory)?;
    let staging = directory.join(format!(".srazer-{}.desktop.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&staging)?;
    let result = file
        .write_all(contents.as_bytes())
        .and_then(|_| fs::rename(&staging, path));
    if result.is_err() {
        let _ = fs::remove_file(staging);
    }
    result
}

/// Quotes the executable according to both Exec and desktop-entry escaping rules.
fn desktop_entry(executable: &Path, window_icon: Option<&Path>, no_display: bool) -> io::Result<String> {
    let path = executable
        .to_str()
        .filter(|path| !path.chars().any(char::is_control))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "Caminho do executável incompatível com o iniciador.",
            )
        })?;
    let mut command = String::from("\"");
    for character in path.chars() {
        match character {
            '%' => command.push('%'),
            '\\' | '"' | '$' | '`' => command.push('\\'),
            _ => {}
        }
        command.push(character);
    }
    command.push('"');
    if window_icon.is_none() { command.push_str(" --daemon"); }
    let entry = KeyFile::new();
    for (key, value) in [
        ("Type", "Application"),
        ("Name", "SRazer"),
        ("Icon", "audio-headphones"),
        ("Exec", &command),
    ] {
        entry.set_string(GROUP, key, value);
    }
    if let Some(icon) = window_icon {
        let icon = icon.to_str().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Caminho do ícone inválido."))?;
        entry.set_string(GROUP, "Icon", icon);
        entry.set_string(GROUP, "StartupWMClass", "io.github.eusoupremissa.SRazer");
        entry.set_string(GROUP, "Categories", "AudioVideo;Audio;");
        entry.set_boolean(GROUP, "Terminal", false);
    }
    if no_display { entry.set_boolean(GROUP, "NoDisplay", true); }
    entry.set_boolean(GROUP, OWNER, true);
    Ok(entry.to_data().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_entry_exposes_a_menu_launcher_with_the_taskbar_icon() {
        let data = desktop_entry(Path::new("/tmp/srazer"), Some(Path::new("/tmp/srazer.png")), false).unwrap();
        let entry = KeyFile::new();
        entry.load_from_data(&data, KeyFileFlags::NONE).unwrap();
        assert_eq!(entry.string(GROUP, "StartupWMClass").unwrap(), "io.github.eusoupremissa.SRazer");
        assert_eq!(entry.string(GROUP, "Icon").unwrap(), "/tmp/srazer.png");
        assert!(!entry.boolean(GROUP, "NoDisplay").unwrap_or(false));
        assert_eq!(entry.string(GROUP, "Categories").unwrap(), "AudioVideo;Audio;");
        assert!(!entry.string(GROUP, "Exec").unwrap().contains("--daemon"));
    }

    /// Keeps a user's hidden menu entry hidden when registering the window icon again.
    #[test]
    fn hidden_menu_entry_retains_icon_and_executable() {
        let data = desktop_entry(Path::new("/tmp/srazer"), Some(Path::new("/tmp/srazer.png")), true).unwrap();
        let entry = KeyFile::new();
        entry.load_from_data(&data, KeyFileFlags::NONE).unwrap();
        assert!(entry.boolean(GROUP, "NoDisplay").unwrap());
        assert_eq!(entry.string(GROUP, "Icon").unwrap(), "/tmp/srazer.png");
        assert_eq!(entry.string(GROUP, "Exec").unwrap(), "\"/tmp/srazer\"");
    }

    /// Checks that spaces and reserved Exec characters survive the Desktop Entry parser.
    #[test]
    fn launcher_preserves_executable_path() {
        let executable = Path::new("/tmp/Minha Pasta/srazer%$");
        let data = desktop_entry(executable, None, false).unwrap();
        let parsed = KeyFile::new();
        parsed.load_from_data(&data, KeyFileFlags::NONE).unwrap();
        assert_eq!(
            parsed.string(GROUP, "Exec").unwrap(),
            r#""/tmp/Minha Pasta/srazer%%\$" --daemon"#
        );
        assert!(parsed.boolean(GROUP, OWNER).unwrap());
    }
}
