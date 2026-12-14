use std::path::PathBuf;
use std::process::Command;
use crate::paths::base_dir;

#[tauri::command]
pub fn pick_audio_file() -> Result<Option<String>, String> {
    let out = Command::new("osascript")
        .args(["-e", "POSIX path of (choose file with prompt \"Pilih rekaman suara referensi (mp3/wav/m4a)\")"])
        .output()
        .map_err(|e| format!("Gagal membuka pemilih file: {e}"))?;
    if !out.status.success() {
        return Ok(None); // user cancelled
    }
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok(if path.is_empty() { None } else { Some(path) })
}



pub fn store_path(name: &str) -> Result<PathBuf, String> {
    match name {
        "dictionary" | "profiles" | "queue" | "settings" => {
            Ok(base_dir().join(format!("{name}.json")))
        }
        _ => Err("Nama data tidak dikenal.".into()),
    }
}

pub fn load_store(name: &str) -> serde_json::Value {
    store_path(name).ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| serde_json::json!(null))
}

pub fn save_store(name: &str, data: &serde_json::Value) -> Result<(), String> {
    let path = store_path(name)?;
    std::fs::create_dir_all(base_dir()).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(data).unwrap_or_default())
        .map_err(|e| format!("Gagal menyimpan {name}: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("Gagal menyimpan {name}: {e}"))
}

#[tauri::command]
pub fn store_get(name: String) -> serde_json::Value {
    load_store(&name)
}

#[tauri::command]
pub fn store_save(name: String, data: serde_json::Value) -> Result<(), String> {
    save_store(&name, &data)
}

#[tauri::command]
pub fn notify(title: String, msg: String) {
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!(
        "display notification \"{}\" with title \"{}\"",
        esc(&msg), esc(&title));
    let _ = Command::new("osascript").args(["-e", &script]).status();
}

#[tauri::command]
pub fn pick_file(kind: String) -> Result<Option<String>, String> {
    let prompt = match kind.as_str() {
        "script" => "Pilih file naskah (.txt/.md)",
        "music" => "Pilih file musik latar (mp3/wav/m4a)",
        "json" => "Pilih file JSON kamus",
        _ => "Pilih file",
    };
    let script = format!("POSIX path of (choose file with prompt \"{prompt}\")");
    let out = Command::new("osascript").args(["-e", &script]).output()
        .map_err(|e| format!("Gagal membuka pemilih file: {e}"))?;
    if !out.status.success() {
        return Ok(None);
    }
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok(if path.is_empty() { None } else { Some(path) })
}

#[tauri::command]
pub fn read_text_file(path: String) -> Result<String, String> {
    let p = PathBuf::from(&path);
    let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
    if !["txt", "md", "json"].contains(&ext.as_str()) {
        return Err(format!("Format .{ext} tidak didukung. Pakai .txt, .md, atau .json."));
    }
    let meta = std::fs::metadata(&p).map_err(|_| "File tidak ditemukan.".to_string())?;
    if meta.len() > 2_000_000 {
        return Err("File terlalu besar (maks 2 MB).".into());
    }
    std::fs::read_to_string(&p).map_err(|e| format!("Gagal membaca file: {e}"))
}

