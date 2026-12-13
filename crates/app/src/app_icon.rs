//! The app's icon at runtime. Bundled builds get theirs from the platform
//! (the `.app`'s `icon.icns`, the `.exe`'s embedded `icon.ico`, Linux's
//! `rustyedit.desktop`); this covers macOS running the bare binary (e.g.
//! `cargo run`), where the Dock would otherwise show a generic icon.

/// Sets the Dock icon. Call on the main thread once the app is running.
#[cfg(target_os = "macos")]
pub(crate) fn install() {
    use objc2::AllocAnyThread;
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    static ICON: &[u8] = include_bytes!("../../../assets/icon.png");
    let Some(mtm) = objc2::MainThreadMarker::new() else {
        return;
    };
    let data = NSData::with_bytes(ICON);
    let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    // SAFETY: on the main thread, with a valid image.
    unsafe { app.setApplicationIconImage(Some(&image)) };
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn install() {}
