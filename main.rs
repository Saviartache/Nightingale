#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(feature = "desktop-test")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--test-ui")
    {
        return nightingale::app::desktop::run();
    }
    nightingale::app::run()?;
    Ok(())
}
