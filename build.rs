fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(feature = "desktop")]
    nightingale_icons::build()?;
    Ok(())
}
