use super::*;

#[test]
fn executable_must_be_absolute_and_cannot_inject_another_directive() {
    assert!(entry(Path::new("nightingale")).is_err());
    let injected = std::env::temp_dir().join("nightingale\nName=another");
    assert!(entry(&injected).is_err());
}

#[cfg(unix)]
#[test]
fn startup_registration_is_opt_in_atomic_and_reversible() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("startup/Nightingale");
    let data = entry(Path::new("/My Music/Nightingale")).unwrap();
    assert!(!registration(&path, &data, None).unwrap());
    assert!(!path.parent().unwrap().exists());
    for desired in [true, true, false, false] {
        assert_eq!(registration(&path, &data, Some(desired)).unwrap(), desired);
        assert_eq!(registration(&path, &data, None).unwrap(), desired);
    }
}

#[cfg(unix)]
#[test]
fn startup_registration_never_overwrites_or_removes_unrelated_files() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("Nightingale");
    let other = temp.path().join("custom");
    std::fs::write(&other, "custom").unwrap();
    std::os::unix::fs::symlink(&other, &path).unwrap();
    for desired in [true, false] {
        assert!(registration(&path, "custom", Some(desired)).is_err());
        assert!(registration(&other, "app", Some(desired)).is_err());
    }
    assert!(path.is_symlink());
    assert_eq!(std::fs::read_to_string(other).unwrap(), "custom");
}

#[test]
fn desktop_entry_quotes_exec_and_escapes_value_and_field_codes() {
    let output = desktop_entry(r#"/tmp/Music 100%/$x "song"\file"#).unwrap();
    assert!(output.contains(r#"Exec="/tmp/Music 100%%/\\$x \\"song\\"\\\\file""#));
    assert!(desktop_entry("/tmp/invalid=path").is_err());
}

#[test]
fn launch_agent_encodes_xml_and_does_not_restart_the_app_after_exit() {
    let output = launch_agent("/Music & Audio/<Night>");
    assert!(output.contains("<string>/Music &amp; Audio/&lt;Night&gt;</string>"));
    assert!(output.contains("<key>RunAtLoad</key><true/>"));
    assert!(!output.contains("KeepAlive"));
}

#[test]
fn run_command_quotes_spaces_and_rejects_long_or_ambiguous_names() {
    let path = r"C:\Program Files\Nightingale\nightingale.exe";
    assert_eq!(run_command(path).unwrap(), format!("\"{path}\""));
    assert!(run_command(&"x".repeat(259)).is_err());
    assert!(run_command("invalid\"path").is_err());
}
