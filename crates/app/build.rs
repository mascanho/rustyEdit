//! Embeds the app icon in the Windows executable (see `rustyedit.rc`).
//! Other platforms get theirs from their bundles: `scripts/bundle-mac.sh`
//! on macOS, `scripts/install-linux.sh` on Linux.

fn main() {
    println!("cargo:rerun-if-changed=rustyedit.rc");
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("rustyedit.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("embed the Windows icon");
    }
}
