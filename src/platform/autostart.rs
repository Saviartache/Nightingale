use std::{io, path::Path};

#[cfg(test)]
#[path = "../../tests/platform/autostart.rs"]
mod tests;

const ID: &str = "io.github.saviartache.nightingale";

pub(crate) fn configure(desired: Option<bool>) -> io::Result<bool> {
    let data = entry(&std::env::current_exe()?)?;
    #[cfg(windows)]
    return registration(&data, desired);

    #[cfg(unix)]
    {
        #[cfg(target_os = "macos")]
        let destination =
            dirs::home_dir().map(|dir| dir.join(format!("Library/LaunchAgents/{ID}.plist")));
        #[cfg(not(target_os = "macos"))]
        let destination = dirs::config_dir().map(|dir| dir.join(format!("autostart/{ID}.desktop")));
        let path = destination.ok_or_else(|| io::Error::other("Нет каталога автозапуска"))?;
        registration(&path, &data, desired)
    }
}

fn entry(path: &Path) -> io::Result<String> {
    let name = path
        .to_str()
        .filter(|s| path.is_absolute() && !s.chars().any(char::is_control))
        .ok_or_else(|| io::Error::other("Недопустимый путь к приложению"))?;
    #[cfg(windows)]
    return run_command(name);
    #[cfg(target_os = "macos")]
    return Ok(launch_agent(name));
    #[cfg(all(unix, not(target_os = "macos")))]
    return desktop_entry(name);
}

#[cfg(any(test, target_os = "macos"))]
fn launch_agent(name: &str) -> String {
    let program = name
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>{ID}</string>
<key>ProgramArguments</key><array><string>{program}</string></array>
<key>RunAtLoad</key><true/>
</dict></plist>
"#
    )
}

#[cfg(any(test, all(unix, not(target_os = "macos"))))]
fn desktop_entry(name: &str) -> io::Result<String> {
    if name.contains('=') {
        return Err(io::Error::other("Путь к приложению содержит знак ="));
    }
    // Desktop files unescape the value before parsing the quoted Exec argument.
    let mut entry = String::from("[Desktop Entry]\nType=Application\nName=Nightingale\nExec=\"");
    for c in name.chars() {
        match c {
            '\\' => entry.push_str(r"\\\\"),
            '"' | '$' | '`' => entry.push_str(r"\\"),
            '%' => entry.push('%'),
            _ => {}
        }
        if c != '\\' {
            entry.push(c);
        }
    }
    entry.push_str("\"\nTerminal=false\n");
    Ok(entry)
}

#[cfg(unix)]
fn registration(path: &Path, data: &str, desired: Option<bool>) -> io::Result<bool> {
    use std::fs;
    use std::io::{ErrorKind, Read, Write};
    use std::os::unix::fs::DirBuilderExt;
    let present = match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => {
            let mut existing = String::new();
            fs::File::open(path)?
                .take(data.len() as u64 + 1)
                .read_to_string(&mut existing)?;
            if existing != data {
                return Err(io::Error::other("Найдена другая запись автозапуска"));
            }
            true
        }
        Ok(_) => return Err(io::Error::other("Недопустимый файл автозапуска")),
        Err(e) if e.kind() == ErrorKind::NotFound => false,
        Err(e) => return Err(e),
    };
    match desired {
        Some(true) if !present => {
            let dir = path
                .parent()
                .ok_or_else(|| io::Error::other("Нет каталога"))?;
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)?;
            let mut file = tempfile::NamedTempFile::new_in(dir)?;
            file.write_all(data.as_bytes())?;
            file.as_file().sync_all()?;
            file.persist_noclobber(path).map_err(|e| e.error)?;
        }
        Some(false) if present => fs::remove_file(path)?,
        _ => {}
    }
    Ok(desired.unwrap_or(present))
}

#[cfg(any(test, windows))]
fn run_command(name: &str) -> io::Result<String> {
    if name.contains('"') || name.encode_utf16().count() > 258 {
        return Err(io::Error::other("Недопустимый путь для автозапуска"));
    }
    Ok(format!("\"{name}\""))
}

#[cfg(windows)]
fn registration(data: &str, desired: Option<bool>) -> io::Result<bool> {
    use windows::core::HRESULT;
    use windows_registry::CURRENT_USER;
    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    let present = match CURRENT_USER.open(KEY).and_then(|key| key.get_string(ID)) {
        Ok(value) if value == data => true,
        Ok(_) => return Err(io::Error::other("Найдена другая запись автозапуска")),
        Err(e) if e.code() == HRESULT::from_win32(2) => false,
        Err(e) => return Err(io::Error::other(e)),
    };
    match desired {
        Some(true) if !present => CURRENT_USER
            .create(KEY)
            .and_then(|key| key.set_string(ID, data))
            .map_err(io::Error::other)?,
        Some(false) if present => CURRENT_USER
            .options()
            .write()
            .open(KEY)
            .and_then(|key| key.remove_value(ID))
            .map_err(io::Error::other)?,
        _ => {}
    }
    Ok(desired.unwrap_or(present))
}
