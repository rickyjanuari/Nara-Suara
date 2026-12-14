use std::path::PathBuf;
use std::process::Command;

/// Compile mic-helper (Swift/AVFoundation) ke binaries/mic-helper-<target>
/// agar ikut ter-bundle sebagai externalBin di dalam NaraSuara.app.
/// Hanya macOS; di platform lain dilewati (rekaman fallback ffmpeg).
fn build_mic_helper() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let src = manifest.join("mic-helper/main.swift");
    let plist = manifest.join("mic-helper/Info.plist");
    println!("cargo:rerun-if-changed={}", src.display());
    println!("cargo:rerun-if-changed={}", plist.display());
    let target = std::env::var("TARGET").unwrap_or_else(|_| "aarch64-apple-darwin".into());
    let out_dir = manifest.join("binaries");
    let out = out_dir.join(format!("mic-helper-{target}"));
    // Lewati compile ulang bila binary lebih baru dari source.
    let fresh = |p: &PathBuf| p.metadata().and_then(|m| m.modified()).ok();
    if let (Some(o), Some(s), Some(pl)) = (fresh(&out), fresh(&src), fresh(&plist)) {
        if o >= s && o >= pl {
            return;
        }
    }
    std::fs::create_dir_all(&out_dir).expect("buat folder binaries");
    let status = Command::new("swiftc")
        .args(["-O", "-o"])
        .arg(&out)
        .arg(&src)
        .args([
            "-Xlinker", "-sectcreate", "-Xlinker", "__TEXT",
            "-Xlinker", "__info_plist", "-Xlinker",
        ])
        .arg(&plist)
        .status()
        .expect("swiftc tidak ditemukan — install Xcode Command Line Tools untuk build mic-helper");
    assert!(status.success(), "compile mic-helper gagal");
}

fn main() {
    build_mic_helper();
    tauri_build::build()
}
