use std::path::PathBuf;

/// Data directory: engines, voice library, outputs.
/// Override with NARASUARA_DATA_DIR; default keeps the legacy
/// ~/voxcpm-ricky location so existing installs keep working.
pub fn base_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("NARASUARA_DATA_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join("voxcpm-ricky")
}

pub fn outputs_dir() -> PathBuf {
    base_dir().join("outputs")
}



pub fn fast_bin() -> PathBuf {
    base_dir().join("bin/voxcpm")
}



pub fn voices_dir() -> PathBuf {
    base_dir().join("voices")
}

/// If the data dir has a loose ref.wav but no voice library yet, adopt it
/// as the default voice "Suara Utama". Existing libraries are untouched.


pub fn ffmpeg_bin() -> &'static str {
    "/opt/homebrew/bin/ffmpeg"
}

pub fn ensure_in_outputs(path: &str) -> Result<PathBuf, String> {
    let root = outputs_dir().canonicalize()
        .map_err(|_| "Folder outputs belum ada.".to_string())?;
    let p = PathBuf::from(path).canonicalize()
        .map_err(|_| "File tidak ditemukan.".to_string())?;
    if !p.starts_with(&root) {
        return Err("File di luar folder outputs.".into());
    }
    Ok(p)
}


