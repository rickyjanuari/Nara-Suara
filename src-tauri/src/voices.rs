use serde::Serialize;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use tauri::State;
use crate::audio::probe_duration;
use crate::paths::{base_dir, ffmpeg_bin, voices_dir};
use crate::workers::AppState;

pub fn ensure_default_voice() {
    if voices_dir().exists()
        && std::fs::read_dir(voices_dir()).map(|mut d| d.next().is_some()).unwrap_or(false)
    {
        return;
    }
    let src = base_dir().join("ref.wav");
    if !src.exists() {
        return;
    }
    let dir = voices_dir().join("utama");
    let ref_dst = dir.join("ref.wav");
    let _ = std::fs::create_dir_all(&dir);
    if std::fs::copy(&src, &ref_dst).is_ok() {
        let meta = serde_json::json!({
            "name": "Suara Utama", "transcript": null,
            "created": chrono::Local::now().format("%Y-%m-%d").to_string(),
            "duration_s": probe_duration(&ref_dst), "default": true,
        });
        let _ = std::fs::write(dir.join("meta.json"), meta.to_string());
    }
}

pub fn slugify(name: &str) -> String {
    let mut slug = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    slug.trim_matches('-').to_string()
}

#[derive(Serialize)]
pub struct VoiceItem {
    pub slug: String,
    pub name: String,
    pub ref_path: String,
    pub transcript: Option<String>,
    pub duration_s: Option<f64>,
    pub is_default: bool,
    pub owner: Option<String>,
    pub consent_note: Option<String>,
    pub consent_date: Option<String>,
    pub source: Option<String>,
}

#[tauri::command]
pub fn list_voices() -> Vec<VoiceItem> {
    ensure_default_voice();
    let mut items = Vec::new();
    if let Ok(entries) = std::fs::read_dir(voices_dir()) {
        for e in entries.flatten() {
            let dir = e.path();
            let ref_path = dir.join("ref.wav");
            if !dir.is_dir() || !ref_path.exists() {
                continue;
            }
            let slug = e.file_name().to_string_lossy().to_string();
            let meta: serde_json::Value = std::fs::read_to_string(dir.join("meta.json"))
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_else(|| serde_json::json!({}));
            items.push(VoiceItem {
                name: meta.get("name").and_then(|v| v.as_str()).unwrap_or(&slug).to_string(),
                transcript: meta.get("transcript").and_then(|v| v.as_str())
                    .filter(|t| !t.trim().is_empty()).map(|t| t.to_string()),
                duration_s: meta.get("duration_s").and_then(|v| v.as_f64()),
                is_default: meta.get("default").and_then(|v| v.as_bool()).unwrap_or(false),
                owner: meta.get("owner").and_then(|v| v.as_str()).map(|s| s.to_string()),
                consent_note: meta.get("consent_note").and_then(|v| v.as_str()).map(|s| s.to_string()),
                consent_date: meta.get("consent_date").and_then(|v| v.as_str()).map(|s| s.to_string()),
                source: meta.get("source").and_then(|v| v.as_str()).map(|s| s.to_string()),
                ref_path: ref_path.to_string_lossy().to_string(),
                slug,
            });
        }
    }
    items.sort_by(|a, b| b.is_default.cmp(&a.is_default).then(a.name.cmp(&b.name)));
    items
}

#[tauri::command]
pub fn add_voice(
    name: String,
    transcript: Option<String>,
    source_path: String,
    denoise: Option<bool>,
    owner: Option<String>,
    consent_note: Option<String>,
    source: Option<String>,
) -> Result<serde_json::Value, String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("Isi nama suara dulu.".into());
    }
    let src = PathBuf::from(&source_path);
    if !src.exists() {
        return Err("File rekaman tidak ditemukan.".into());
    }
    let ext = src.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
    if !["mp3", "wav", "m4a", "aac", "ogg", "flac"].contains(&ext.as_str()) {
        return Err(format!("Format .{ext} tidak didukung. Pakai mp3, wav, atau m4a."));
    }
    ensure_default_voice();
    let base_slug = slugify(&name);
    if base_slug.is_empty() {
        return Err("Nama suara tidak valid.".into());
    }
    let mut slug = base_slug.clone();
    let mut n = 2;
    while voices_dir().join(&slug).exists() {
        slug = format!("{base_slug}-{n}");
        n += 1;
    }
    let dir = voices_dir().join(&slug);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Gagal membuat folder suara: {e}"))?;
    let dst = dir.join("ref.wav");
    let af = if denoise.unwrap_or(false) {
        "highpass=f=80,afftdn=nf=-25,loudnorm=I=-16:TP=-1.5:LRA=11"
    } else {
        "loudnorm=I=-16:TP=-1.5:LRA=11"
    };
    let status = Command::new("/opt/homebrew/bin/ffmpeg")
        .args(["-y", "-v", "error", "-i"])
        .arg(&src)
        .args(["-af", af, "-ar", "16000", "-ac", "1"])
        .arg(&dst)
        .status()
        .map_err(|e| format!("ffmpeg tidak bisa dijalankan: {e}"))?;
    if !status.success() || !dst.exists() {
        let _ = std::fs::remove_dir_all(&dir);
        return Err("Gagal mengonversi rekaman. Pastikan file audionya valid.".into());
    }
    let duration = probe_duration(&dst).unwrap_or(0.0);
    if duration < 1.0 {
        let _ = std::fs::remove_dir_all(&dir);
        return Err("Rekaman terlalu pendek (di bawah 1 detik).".into());
    }
    let warning = if duration < 3.0 {
        Some("Rekaman di bawah 3 detik — hasil clone mungkin kurang mirip. Idealnya 10–30 detik.".to_string())
    } else if duration > 30.0 {
        Some("Rekaman di atas 30 detik — tetap dipakai, tapi 10–30 detik biasanya paling bagus.".to_string())
    } else {
        None
    };
    let meta = serde_json::json!({
        "name": name,
        "transcript": transcript.filter(|t| !t.trim().is_empty()),
        "created": chrono::Local::now().format("%Y-%m-%d").to_string(),
        "duration_s": (duration * 100.0).round() / 100.0,
        "default": false,
        "owner": owner.filter(|t| !t.trim().is_empty()),
        "consent_note": consent_note.filter(|t| !t.trim().is_empty()),
        "consent_date": chrono::Local::now().format("%Y-%m-%d").to_string(),
        "source": source.filter(|t| !t.trim().is_empty()),
    });
    std::fs::write(dir.join("meta.json"), meta.to_string())
        .map_err(|e| format!("Gagal menyimpan data suara: {e}"))?;
    Ok(serde_json::json!({
        "slug": slug, "name": name, "duration_s": duration, "warning": warning,
        "ref_path": dst.to_string_lossy(),
    }))
}

#[tauri::command]
pub fn update_voice(
    slug: String,
    name: String,
    transcript: Option<String>,
    owner: Option<String>,
    consent_note: Option<String>,
    source: Option<String>,
) -> Result<serde_json::Value, String> {
    if slug.contains('/') || slug.contains('\\') || slug.contains("..") {
        return Err("Slug suara tidak valid.".into());
    }
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("Nama suara tidak boleh kosong.".into());
    }
    let meta_path = voices_dir().join(&slug).join("meta.json");
    if !meta_path.exists() {
        return Err("Suara tidak ditemukan.".into());
    }
    let mut meta: serde_json::Value = std::fs::read_to_string(&meta_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    meta["name"] = serde_json::json!(name);
    meta["transcript"] = match transcript.filter(|t| !t.trim().is_empty()) {
        Some(t) => serde_json::json!(t.trim()),
        None => serde_json::Value::Null,
    };
    for (key, val) in [("owner", owner), ("consent_note", consent_note), ("source", source)] {
        if let Some(v) = val {
            meta[key] = if v.trim().is_empty() { serde_json::Value::Null }
                        else { serde_json::json!(v.trim()) };
        }
    }
    if meta.get("consent_date").is_none() {
        meta["consent_date"] = serde_json::json!(
            chrono::Local::now().format("%Y-%m-%d").to_string());
    }
    let s = serde_json::to_string_pretty(&meta).unwrap_or_default();
    std::fs::write(&meta_path, s).map_err(|e| format!("Gagal menyimpan meta suara: {e}"))?;
    Ok(meta)
}

pub fn valid_voice_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && !slug.starts_with('-')
        && !slug.ends_with('-')
}

#[tauri::command]
pub fn delete_voice(slug: String) -> Result<(), String> {
    // Validasi slug SEBELUM menyentuh filesystem (anti path traversal).
    if !valid_voice_slug(&slug) {
        return Err("Nama suara tidak valid.".into());
    }
    let meta: serde_json::Value = std::fs::read_to_string(
        voices_dir().join(&slug).join("meta.json"))
        .ok().and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    if meta.get("default").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Err("Suara utama tidak bisa dihapus.".into());
    }
    let dir = voices_dir().join(&slug);
    if !dir.exists() {
        return Err("Suara tidak ditemukan.".into());
    }
    std::fs::remove_dir_all(&dir).map_err(|e| format!("Gagal menghapus suara: {e}"))
}


// ---------- Fitur v0.3.0: kamus, profil custom, antrean, export, musik,
// rekam suara, transkrip, notifikasi, API lokal ----------


// ---------- Rekam suara (mic-helper native AVFoundation) ----------
//
// Riwayat: perekaman lama memakai subprocess ffmpeg avfoundation. App
// berjalan dengan hardened runtime TANPA entitlement audio-input, sehingga
// macOS menolak akses mikrofon diam-diam dan ffmpeg menulis bisu digital
// (-91 dB) tanpa prompt izin pernah muncul. Sekarang: entitlement
// com.apple.security.device.audio-input (Entitlements.plist) + helper Swift
// di dalam bundle (mic-helper) yang meminta izin lewat AVFoundation
// sehingga prompt teratribusi ke NaraSuara. ffmpeg hanya fallback bila
// helper tidak ada (mis. build non-macOS).

/// Path mic-helper: di samping executable (bundle .app / target debug),
/// atau hasil compile build.rs saat development.
fn mic_helper_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let mut candidates = vec![dir.join("mic-helper")];
    // target/<profile>/../../binaries/mic-helper-<triple> (dev)
    if let Some(root) = dir.ancestors().nth(2) {
        if let Ok(entries) = std::fs::read_dir(root.join("binaries")) {
            for e in entries.flatten() {
                if e.file_name().to_string_lossy().starts_with("mic-helper") {
                    candidates.push(e.path());
                }
            }
        }
    }
    candidates.into_iter().find(|c| c.exists())
}

/// Status izin mikrofon: authorized | denied | notDetermined | restricted | unknown.
fn mic_status() -> String {
    if let Some(helper) = mic_helper_path() {
        if let Ok(out) = Command::new(helper).arg("status").output() {
            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                if let Some(st) = v.get("status").and_then(|x| x.as_str()) {
                    return st.to_string();
                }
            }
        }
    }
    "unknown".into()
}

#[tauri::command]
pub fn mic_permission_status() -> String {
    mic_status()
}

/// Buka panel Privasi > Mikrofon di Pengaturan macOS.
#[tauri::command]
pub fn open_mic_settings() -> Result<(), String> {
    Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone")
        .status()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Rekaman dianggap bisu bila peak di bawah ambang ini (dBFS).
/// Bisu digital akibat izin ditolak = -91 dB; suara pelan pun > -50 dB.
pub fn is_silent_peak(peak_db: f64) -> bool {
    peak_db < -60.0
}

fn silent_error() -> String {
    if mic_status() == "denied" {
        "Izin Mikrofon untuk NaraSuara ditolak macOS. Klik tombol \"Buka Pengaturan Mikrofon\", aktifkan NaraSuara, lalu rekam lagi.".into()
    } else {
        "Rekaman bisu — mikrofon tidak menangkap suara. Pastikan input yang benar aktif di Pengaturan macOS > Suara > Input, lalu rekam lagi.".into()
    }
}

#[tauri::command]
pub fn start_recording(state: State<AppState>) -> Result<String, String> {
    let mut guard = state.recording.lock().unwrap();
    if guard.is_some() {
        return Err("Rekaman sudah berjalan.".into());
    }
    let dir = base_dir().join("recordings");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let out = dir.join(format!("rekaman-{stamp}.wav"));

    if let Some(helper) = mic_helper_path() {
        let mut child = Command::new(&helper)
            .arg("record").arg(&out)
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Gagal menjalankan mic-helper: {e}"))?;
        // Teruskan baris JSON helper lewat channel.
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        if let Some(stdout) = child.stdout.take() {
            std::thread::spawn(move || {
                use std::io::BufRead;
                for line in std::io::BufReader::new(stdout).lines() {
                    match line {
                        Ok(l) => { if tx.send(l).is_err() { break; } }
                        Err(_) => break,
                    }
                }
            });
        }
        // Tunggu event pertama: "started" (setelah user klik Allow bila
        // prompt muncul) atau error denied. Maks 120 detik untuk prompt.
        match rx.recv_timeout(std::time::Duration::from_secs(120)) {
            Ok(line) => {
                let v: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
                match v.get("event").and_then(|x| x.as_str()) {
                    Some("started") => {
                        *guard = Some((child, out.clone(), Some(rx)));
                        return Ok(out.to_string_lossy().to_string());
                    }
                    _ if v.get("error").and_then(|x| x.as_str()) == Some("denied") => {
                        let _ = child.wait();
                        return Err(silent_error());
                    }
                    _ => {
                        let _ = child.kill();
                        return Err(format!("mic-helper gagal mulai: {line}"));
                    }
                }
            }
            Err(_) => {
                let _ = child.kill();
                return Err("mic-helper tidak merespons. Coba lagi; bila prompt izin muncul, klik Allow.".into());
            }
        }
    }

    // Fallback ffmpeg avfoundation (helper tidak tersedia).
    let mut last_err = String::new();
    for device in [":0", ":MacBook Pro Microphone"] {
        match Command::new(ffmpeg_bin())
            .args(["-y", "-v", "error", "-f", "avfoundation", "-i", device,
                   "-ar", "48000", "-ac", "1"])
            .arg(&out)
            .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped())
            .spawn()
        {
            Ok(mut child) => {
                std::thread::sleep(std::time::Duration::from_millis(250));
                match child.try_wait() {
                    Ok(None) => {
                        *guard = Some((child, out.clone(), None));
                        return Ok(out.to_string_lossy().to_string());
                    }
                    Ok(Some(_)) => {
                        if let Ok(output) = child.wait_with_output() {
                            last_err = String::from_utf8_lossy(&output.stderr).trim().to_string();
                        }
                    }
                    Err(e) => last_err = e.to_string(),
                }
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    Err(format!("Gagal mulai rekam ({last_err}). Pastikan izin Mikrofon untuk NaraSuara aktif di Pengaturan macOS > Privasi & Keamanan > Mikrofon."))
}

#[tauri::command]
pub fn stop_recording(state: State<AppState>) -> Result<serde_json::Value, String> {
    let taken = state.recording.lock().unwrap().take();
    let (mut child, out, rx) = taken.ok_or("Tidak ada rekaman yang berjalan.")?;
    let mut peak_db: Option<f64> = None;
    if let Some(rx) = rx {
        // mic-helper: perintah stop via stdin, tunggu event done + peak.
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(b"stop
");
            let _ = stdin.flush();
        }
        if let Ok(line) = rx.recv_timeout(std::time::Duration::from_secs(10)) {
            let v: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
            peak_db = v.get("peak_db").and_then(|x| x.as_f64());
        }
        let _ = child.wait();
    } else {
        // ffmpeg: berhenti rapi dengan 'q' di stdin + SIGINT.
        let pid = child.id();
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(b"q
");
            let _ = stdin.flush();
        }
        let _ = Command::new("/bin/kill").args(["-INT", &pid.to_string()]).status();
        let _ = child.wait();
    }
    if !out.exists() {
        return Err("Rekaman gagal tersimpan. Cek izin Mikrofon di Pengaturan macOS.".into());
    }
    let dur = probe_duration(&out).unwrap_or(0.0);
    // Deteksi bisu dari peak sebenarnya; fallback volumedetect ffmpeg.
    if peak_db.is_none() {
        if let Ok(vol) = Command::new(ffmpeg_bin())
            .args(["-i"]).arg(&out)
            .args(["-af", "volumedetect", "-f", "null", "-"])
            .output()
        {
            let err = String::from_utf8_lossy(&vol.stderr);
            for line in err.lines() {
                if line.contains("max_volume:") {
                    peak_db = line.split(':').last()
                        .and_then(|x| x.trim().trim_end_matches(" dB").parse::<f64>().ok());
                }
            }
        }
    }
    if let Some(peak) = peak_db {
        if is_silent_peak(peak) {
            return Err(silent_error());
        }
    }
    if dur < 0.5 {
        return Err("Rekaman terlalu pendek. Rekam minimal beberapa detik.".into());
    }
    Ok(serde_json::json!({
        "path": out.to_string_lossy(), "duration_s": (dur * 100.0).round() / 100.0,
        "peak_db": peak_db,
    }))
}

#[cfg(test)]
mod mic_tests {
    use super::is_silent_peak;
    #[test]
    fn silent_detection() {
        assert!(is_silent_peak(-91.0)); // bisu digital, izin ditolak
        assert!(is_silent_peak(-160.0));
        assert!(!is_silent_peak(-45.0)); // suara pelan
        assert!(!is_silent_peak(-12.0)); // suara normal
    }
}

/// Auto-transkrip sampel suara (mlx-whisper base, Bahasa Indonesia).
#[tauri::command]
pub async fn transcribe_audio(path: String) -> Result<serde_json::Value, String> {
    let p = PathBuf::from(&path);
    if !p.exists() {
        return Err("File audio tidak ditemukan.".into());
    }
    let python = base_dir().join("ane-env/bin/python");
    if !python.exists() {
        return Err("Engine ANE belum terpasang (ane-env tidak ditemukan).".into());
    }
    let script = r#"
import json, sys
import mlx_whisper
r = mlx_whisper.transcribe(sys.argv[1], path_or_hf_repo="mlx-community/whisper-base-mlx", language="id")
print(json.dumps({"text": (r.get("text") or "").strip()}, ensure_ascii=False))
"#;
    let p2 = p.clone();
    let out = tauri::async_runtime::spawn_blocking(move || {
        Command::new(&python).env("PATH", "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin").args(["-c", script]).arg(&p2).output()
    }).await.map_err(|e| format!("Transkrip terputus: {e}"))?
        .map_err(|e| format!("Gagal menjalankan transkrip: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let tail: String = err.lines().rev().take(2).collect::<Vec<_>>()
            .into_iter().rev().collect::<Vec<_>>().join(" ");
        return Err(format!("Auto-transkrip gagal: {tail}"));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let last = stdout.lines().rev().find(|l| l.trim_start().starts_with('{'))
        .ok_or("Hasil transkrip tidak terbaca.")?;
    let v: serde_json::Value = serde_json::from_str(last)
        .map_err(|_| "Hasil transkrip tidak terbaca.".to_string())?;
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_slugify() {
        assert_eq!(slugify("Suara Ricky 01"), "suara-ricky-01");
        assert_eq!(slugify("  ---Hello, World!---  "), "hello-world");
    }

    #[test]
    fn test_valid_voice_slug() {
        // Slug nyata di pustaka harus lolos (termasuk hyphen).
        for ok in ["ricky", "decky", "ricky-baru", "suara-01"] {
            assert!(valid_voice_slug(ok), "{ok} harus valid");
        }
        for bad in ["", "../ricky", "a/b", "a\\b", "-ricky", "ricky-", "ricky baru", ".."] {
            assert!(!valid_voice_slug(bad), "{bad} harus ditolak");
        }
    }

    #[test]
    fn test_delete_voice_dummy_and_default_protected() {
        let base = std::env::temp_dir().join(format!(
            "narasuara-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        for (slug, default) in [("dummy-qa", false), ("utama-qa", true)] {
            let dir = base.join("voices").join(slug);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("ref.wav"), b"RIFF").unwrap();
            std::fs::write(dir.join("meta.json"),
                format!(r#"{{"name":"{slug}","default":{default}}}"#)).unwrap();
        }
        std::env::set_var("NARASUARA_DATA_DIR", &base);
        let del_dummy = delete_voice("dummy-qa".into());
        let del_default = delete_voice("utama-qa".into());
        let del_traversal = delete_voice("../utama-qa".into());
        std::env::remove_var("NARASUARA_DATA_DIR");
        assert!(del_dummy.is_ok(), "dummy harus bisa dihapus: {del_dummy:?}");
        assert!(!base.join("voices/dummy-qa").exists());
        assert!(del_default.is_err(), "suara utama harus dilindungi");
        assert!(base.join("voices/utama-qa").exists());
        assert!(del_traversal.is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}


