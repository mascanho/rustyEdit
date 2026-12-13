//! Regenerates every platform's app icon from `assets/icon.svg` (e.g. after
//! editing the design). Not part of the app; run with
//!
//! ```sh
//! cargo run -p rustyedit-processing --example render_icon
//! ```
//!
//! It writes, all under `assets/`:
//! - `icon.png` (512 px): the README's copy;
//! - `icon.ico`: Windows, embedded in `rustyedit.exe` by `crates/app/build.rs`
//!   (the taskbar, Alt-Tab, the title bar and Explorer all use it);
//! - `linux/icons/hicolor/<n>x<n>/apps/rustyedit.png`: Linux, installed with
//!   `scripts/install-linux.sh` next to `linux/rustyedit.desktop`;
//! - `icon.icns`: macOS, used by `scripts/bundle-mac.sh` (only rebuilt when
//!   run on a Mac, where `iconutil` is).

use std::path::Path;

use resvg::{tiny_skia, usvg};

/// Sizes in the Windows `.ico`, smallest first.
const ICO_SIZES: &[u32] = &[16, 24, 32, 48, 64, 128, 256];
/// Sizes for Linux's hicolor icon theme.
const LINUX_SIZES: &[u32] = &[16, 24, 32, 48, 64, 128, 256, 512];
/// The macOS `.iconset` entries: file name and pixel size.
const ICONSET: &[(&str, u32)] = &[
    ("icon_16x16.png", 16),
    ("icon_16x16@2x.png", 32),
    ("icon_32x32.png", 32),
    ("icon_32x32@2x.png", 64),
    ("icon_128x128.png", 128),
    ("icon_128x128@2x.png", 256),
    ("icon_256x256.png", 256),
    ("icon_256x256@2x.png", 512),
    ("icon_512x512.png", 512),
    ("icon_512x512@2x.png", 1024),
];

fn main() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let svg = std::fs::read_to_string(assets.join("icon.svg")).expect("read icon.svg");
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).expect("parse icon.svg");
    let png = |size: u32| -> Vec<u8> {
        let mut pixmap = tiny_skia::Pixmap::new(size, size).expect("pixmap");
        let scale = size as f32 / tree.size().width();
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        pixmap.encode_png().expect("encode png")
    };
    let write = |path: &Path, bytes: &[u8]| {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).expect("create dir");
        }
        std::fs::write(path, bytes).expect("write");
        println!("wrote {}", path.display());
    };

    write(&assets.join("icon.png"), &png(512));

    let ico: Vec<(u32, Vec<u8>)> = ICO_SIZES.iter().map(|&s| (s, png(s))).collect();
    write(&assets.join("icon.ico"), &ico_file(&ico));

    for &size in LINUX_SIZES {
        let path = assets.join(format!(
            "linux/icons/hicolor/{size}x{size}/apps/rustyedit.png"
        ));
        write(&path, &png(size));
    }

    // macOS: an .iconset folder turned into .icns by Apple's iconutil.
    let iconset = std::env::temp_dir().join("rustyedit-icon.iconset");
    let _ = std::fs::remove_dir_all(&iconset);
    for &(name, size) in ICONSET {
        write(&iconset.join(name), &png(size));
    }
    let icns = assets.join("icon.icns");
    match std::process::Command::new("iconutil")
        .args(["-c", "icns"])
        .arg(&iconset)
        .arg("-o")
        .arg(&icns)
        .status()
    {
        Ok(status) if status.success() => println!("wrote {}", icns.display()),
        _ => eprintln!("iconutil not available: icon.icns was left as it was"),
    }
    let _ = std::fs::remove_dir_all(&iconset);
}

/// A Windows icon file holding each image as PNG (supported since Vista).
fn ico_file(images: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type: icon
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, data) in images {
        // 256 px is written as 0.
        let side = if *size >= 256 { 0 } else { *size as u8 };
        out.extend_from_slice(&[side, side, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes()); // colour planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in images {
        out.extend_from_slice(data);
    }
    out
}
