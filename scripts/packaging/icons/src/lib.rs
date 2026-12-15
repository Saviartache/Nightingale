use image::ExtendedColorType;
use image::codecs::ico::{IcoEncoder, IcoFrame};
use resvg::tiny_skia::{Color, Pixmap, Transform};
use resvg::usvg::{Options, Tree};
use std::{env, fs, path::Path};

const ICON: &str = include_str!("../../../../assets/icon.svg");
const TRAY: &str = include_str!("../../../../assets/tray.svg");
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn build() -> Result<()> {
    println!("cargo::rerun-if-changed=assets/icon.svg");
    println!("cargo::rerun-if-changed=assets/tray.svg");
    let out = env::var_os("OUT_DIR").ok_or("missing Cargo output directory")?;
    let out = Path::new(&out);
    let tree = Tree::from_str(ICON, &Options::default())?;
    render(&tree, 256, false)?.save_png(out.join("icon.png"))?;
    let target = env::var("CARGO_CFG_TARGET_OS")?;
    tray_icon(out, target == "linux")?;
    match target.as_str() {
        "windows" => windows_icon(&tree, out)?,
        "macos" if env::var("PROFILE")? == "release" => mac_iconset(&tree, out)?,
        "linux" if env::var("PROFILE")? == "release" => {
            render(&tree, 512, false)?.save_png(out.join("nightingale.png"))?;
        }
        _ => {}
    }
    Ok(())
}

fn tray_icon(out: &Path, outlined: bool) -> Result<()> {
    let options = Options {
        style_sheet: outlined.then(|| "#edge { display: inline; }".into()),
        ..Options::default()
    };
    let tree = Tree::from_str(TRAY, &options)?;
    let mut mask = Pixmap::new(64, 64).ok_or("invalid tray size")?;
    resvg::render(&tree, Transform::identity(), &mut mask.as_mut());
    mask.save_png(out.join("tray.png"))?;
    Ok(())
}

fn render(tree: &Tree, side: u32, mac: bool) -> Result<Pixmap> {
    let mut image = Pixmap::new(side, side).ok_or("invalid icon size")?;
    let size = side as f32;
    let inset = if mac {
        image.fill(Color::from_rgba8(246, 247, 251, 255));
        size * 3.0 / 32.0
    } else {
        0.0
    };
    let mark = size - 2.0 * inset;
    let scale = mark / tree.size().width();
    let transform = Transform::from_scale(scale, scale).post_translate(inset, inset);
    // Keep the eye on a pixel centre at small taskbar and Dock sizes.
    let small;
    let tree = if side <= 64 {
        let unit = mark / 256.0;
        let align = |v: f32| ((v * unit + inset).floor() + 0.5 - inset) / unit;
        let eye = format!(
            r#"cx="{}" cy="{}" r="{}""#,
            align(184.0),
            align(56.0),
            (0.8 / unit).max(6.0)
        );
        let svg = ICON.replace(r#"cx="184" cy="56" r="6""#, &eye);
        small = Tree::from_str(&svg, &Options::default())?;
        &small
    } else {
        tree
    };
    resvg::render(tree, transform, &mut image.as_mut());
    Ok(image)
}

fn windows_icon(tree: &Tree, out: &Path) -> Result<()> {
    let mut frames = Vec::new();
    for side in [16, 20, 24, 32, 40, 48, 64, 80, 96, 128, 256] {
        let png = render(tree, side, false)?.encode_png()?;
        frames.push(IcoFrame::with_encoded(
            png,
            side,
            side,
            ExtendedColorType::Rgba8,
        )?);
    }
    let path = out.join("nightingale.ico");
    IcoEncoder::new(fs::File::create(&path)?).encode_images(&frames)?;
    for tool in ["WINDRES", "AR", "CROSS_COMPILE", "RC_PATH"] {
        println!("cargo::rerun-if-env-changed={tool}");
    }
    winresource::WindowsResource::new()
        .set_icon(path.to_str().ok_or("non-UTF-8 icon path")?)
        .set("ProductName", "Nightingale")
        .set("FileDescription", "Nightingale")
        .compile_for("Nightingale")?;
    Ok(())
}

fn mac_iconset(tree: &Tree, out: &Path) -> Result<()> {
    let dir = out.join("nightingale.iconset");
    fs::create_dir_all(&dir)?;
    for size in [16, 32, 128, 256, 512] {
        for (suffix, scale) in [("", 1), ("@2x", 2)] {
            let file = format!("icon_{size}x{size}{suffix}.png");
            render(tree, size * scale, true)?.save_png(dir.join(file))?;
        }
    }
    Ok(())
}
