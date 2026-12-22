use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;
use crate::paths::{base_dir, ensure_in_outputs, ffmpeg_bin, outputs_dir};

pub fn split_chunks(text: &str) -> Vec<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= 200 {
        return vec![text];
    }
    // sentence split keeping punctuation
    let mut sentences: Vec<String> = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        cur.push(*c);
        if ".!?…".contains(*c) && (i + 1 >= chars.len() || chars[i + 1] == ' ') {
            sentences.push(cur.trim().to_string());
            cur = String::new();
        }
    }
    if !cur.trim().is_empty() {
        sentences.push(cur.trim().to_string());
    }
    let mut chunks: Vec<String> = Vec::new();
    let mut cur = String::new();
    for sent in sentences {
        let mut s = sent;
        while s.chars().count() > 200 {
            let head: String = s.chars().take(200).collect();
            let cut = head.rfind(',').filter(|&i| i >= 100)
                .or_else(|| head.rfind(' ')).unwrap_or(200);
            let piece: String = s.chars().take(cut).collect();
            if !cur.is_empty() {
                chunks.push(std::mem::take(&mut cur));
            }
            chunks.push(piece.trim().to_string());
            s = s.chars().skip(cut).collect::<String>().trim().to_string();
        }
        if !cur.is_empty() && cur.chars().count() + 1 + s.chars().count() > 200 {
            chunks.push(std::mem::take(&mut cur));
            cur = s;
        } else {
            if !cur.is_empty() { cur.push(' '); }
            cur.push_str(&s);
        }
    }
    if !cur.trim().is_empty() {
        chunks.push(cur.trim().to_string());
    }
    chunks.into_iter().filter(|c| !c.is_empty()).collect()
}

pub fn read_wav_pcm(path: &std::path::Path) -> Result<(Vec<i16>, u32), String> {
    let data = std::fs::read(path).map_err(|e| format!("Gagal membaca hasil audio: {e}"))?;
    if data.len() < 44 || &data[0..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return Err("Hasil audio bukan WAV valid.".into());
    }
    let mut pos = 12usize;
    let (mut fmt_audio, mut channels, mut sr, mut bits) = (1u16, 1u16, 48000u32, 16u16);
    let mut pcm: Option<(usize, usize)> = None;
    while pos + 8 <= data.len() {
        let id = &data[pos..pos + 4];
        let size = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body = pos + 8;
        if id == b"fmt " && body + 16 <= data.len() {
            fmt_audio = u16::from_le_bytes(data[body..body + 2].try_into().unwrap());
            channels = u16::from_le_bytes(data[body + 2..body + 4].try_into().unwrap());
            sr = u32::from_le_bytes(data[body + 4..body + 8].try_into().unwrap());
            bits = u16::from_le_bytes(data[body + 14..body + 16].try_into().unwrap());
        } else if id == b"data" {
            pcm = Some((body, size.min(data.len().saturating_sub(body))));
        }
        pos = body + size + (size % 2);
    }
    let (start, len) = pcm.ok_or("WAV tidak punya data audio.")?;
    let bytes = &data[start..start + len];
    let ch = channels.max(1) as usize;
    let mut samples: Vec<i16> = Vec::new();
    if fmt_audio == 3 && bits == 32 {
        for frame in bytes.chunks_exact(4 * ch) {
            let v = f32::from_le_bytes(frame[0..4].try_into().unwrap());
            samples.push((v.clamp(-1.0, 1.0) * 32767.0) as i16);
        }
    } else if bits == 16 {
        for frame in bytes.chunks_exact(2 * ch) {
            samples.push(i16::from_le_bytes(frame[0..2].try_into().unwrap()));
        }
    } else {
        return Err(format!("Format WAV tidak didukung (format {fmt_audio}, {bits} bit)."));
    }
    Ok((samples, sr))
}

pub fn write_wav_pcm(path: &std::path::Path, samples: &[i16], sr: u32) -> Result<(), String> {
    let data_len = (samples.len() * 2) as u32;
    let mut out: Vec<u8> = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sr.to_le_bytes());
    out.extend_from_slice(&(sr * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(path, out).map_err(|e| format!("Gagal menyimpan audio: {e}"))
}


pub fn srt_time(sec: f64) -> String {
    let ms = (sec * 1000.0).round() as i64;
    format!("{:02}:{:02}:{:02},{:03}",
        ms / 3600000, (ms / 60000) % 60, (ms / 1000) % 60, ms % 1000)
}


#[derive(Serialize)]
pub struct OutputItem {
    name: String,
    path: String,
    dir: Option<String>,
    modified_ms: i64,
    size: u64,
}

#[tauri::command]
pub fn list_outputs() -> Vec<OutputItem> {
    let dir = outputs_dir();
    let _ = std::fs::create_dir_all(&dir);
    let mut items: Vec<OutputItem> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let path = e.path();
            // naskah folder: play its full.wav
            let (path, dir) = if path.is_dir() {
                let full = path.join("full.wav");
                if !full.exists() {
                    continue;
                }
                (full, Some(e.path().to_string_lossy().to_string()))
            } else if path.extension().and_then(|x| x.to_str()) == Some("wav") {
                (path, None)
            } else {
                continue;
            };
            if let Ok(meta) = e.metadata() {
                let modified_ms = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                items.push(OutputItem {
                    name: e.file_name().to_string_lossy().to_string(),
                    path: path.to_string_lossy().to_string(),
                    dir,
                    modified_ms,
                    size: meta.len(),
                });
            }
        }
    }
    items.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms));
    items.truncate(30);
    items
}

#[tauri::command]
pub fn read_audio_base64(path: String) -> Result<String, String> {
    let dir = outputs_dir()
        .canonicalize()
        .map_err(|_| "Folder outputs belum ada.".to_string())?;
    let p = PathBuf::from(&path)
        .canonicalize()
        .map_err(|_| "File audio tidak ditemukan.".to_string())?;
    let rec_dir = base_dir().join("recordings");
    let rec_canon = rec_dir.canonicalize().unwrap_or(rec_dir);
    let voices_dir = base_dir().join("voices");
    let voices_canon = voices_dir.canonicalize().unwrap_or(voices_dir);
    if !p.starts_with(&dir) && !p.starts_with(&rec_canon) && !p.starts_with(&voices_canon) {
        return Err("File di luar folder outputs/voices tidak bisa diputar dari sini.".into());
    }
    let bytes = std::fs::read(&p).map_err(|e| format!("Gagal membaca audio: {e}"))?;
    Ok(STANDARD.encode(bytes))
}

#[tauri::command]
pub fn open_outputs_folder(path: Option<String>) -> Result<(), String> {
    let _ = std::fs::create_dir_all(outputs_dir());
    let dir = match path {
        Some(p) => {
            let canon = PathBuf::from(&p)
                .canonicalize()
                .map_err(|_| "Folder tidak ditemukan.".to_string())?;
            let root = outputs_dir().canonicalize().unwrap_or_else(|_| outputs_dir());
            if !canon.starts_with(&root) {
                return Err("Folder di luar outputs tidak bisa dibuka dari sini.".into());
            }
            canon
        }
        None => outputs_dir(),
    };
    Command::new("open")
        .arg(&dir)
        .spawn()
        .map_err(|e| format!("Gagal membuka folder: {e}"))?;
    Ok(())
}

// ---------- Pustaka suara ----------


pub fn probe_duration(path: &std::path::Path) -> Option<f64> {
    let out = Command::new("/opt/homebrew/bin/ffprobe")
        .args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"])
        .arg(path)
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}


pub fn loudness_target(preset: &str) -> Option<f64> {
    match preset {
        "youtube" | "tiktok" => Some(-14.0),
        "podcast" => Some(-16.0),
        "broadcast" => Some(-23.0),
        _ => None,
    }
}

#[tauri::command]
pub fn export_audio(path: String, format: String, loudnorm: bool,
                    preset: Option<String>) -> Result<serde_json::Value, String> {
    let src = ensure_in_outputs(&path)?;
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("audio").to_string();
    let preset_name = preset.as_deref().unwrap_or("");
    let target = loudness_target(preset_name)
        .or(if loudnorm { Some(-16.0) } else { None });
    let suffix = match target {
        Some(t) => format!("-{}lufs", t.abs() as i64),
        None => "-export".to_string(),
    };
    let ext = if format == "mp3" { "mp3" } else { "wav" };
    let dst = src.with_file_name(format!("{stem}{suffix}.{ext}"));
    let mut cmd = Command::new(ffmpeg_bin());
    cmd.args(["-y", "-v", "error", "-i"]).arg(&src);
    if let Some(t) = target {
        cmd.args(["-af", &format!("loudnorm=I={t}:TP=-1:LRA=11")]);
    }
    cmd.args(["-metadata",
        &format!("comment=Dibuat dengan NaraSuara v{} (clone suara AI lokal VoxCPM2)",
                 env!("CARGO_PKG_VERSION"))]);
    if ext == "mp3" {
        cmd.args(["-codec:a", "libmp3lame", "-q:a", "2"]);
    } else {
        cmd.args(["-ar", "48000", "-ac", "1", "-sample_fmt", "s16"]);
    }
    let status = cmd.arg(&dst).status()
        .map_err(|e| format!("ffmpeg tidak bisa dijalankan: {e}"))?;
    if !status.success() || !dst.exists() {
        return Err("Export gagal. Pastikan ffmpeg terpasang (brew install ffmpeg).".into());
    }
    Ok(serde_json::json!({
        "out": dst.to_string_lossy(),
        "duration_s": probe_duration(&dst).unwrap_or(0.0),
    }))
}

/// Campur musik latar di bawah narasi dengan ducking (sidechain).
#[tauri::command]
pub fn mix_music(
    narration: String,
    music: String,
    volume: f64,
    fade_secs: f64,
) -> Result<serde_json::Value, String> {
    let narr = ensure_in_outputs(&narration)?;
    let mus = PathBuf::from(&music);
    if !mus.exists() {
        return Err("File musik tidak ditemukan.".into());
    }
    let dur = probe_duration(&narr).ok_or("Durasi narasi tidak terbaca.")?;
    let vol = volume.clamp(0.0, 1.0);
    let fade = fade_secs.clamp(0.0, 10.0);
    let fade_out_start = (dur - fade).max(0.0);
    let stem = narr.file_stem().and_then(|s| s.to_str()).unwrap_or("full").to_string();
    let dst = narr.with_file_name(format!("{stem}-music.wav"));
    // Musik di-loop, volumenya diturunkan, ducking saat narasi bicara,
    // fade in/out, lalu dicampur dengan narasi.
    let filter = format!(
        "[1:a]aloop=loop=-1:size=2e9,atrim=0:{dur:.2},asetpts=N/SR/TB,\
         volume={vol:.2},afade=t=in:st=0:d={fade:.2},\
         afade=t=out:st={fade_out_start:.2}:d={fade:.2}[mus];\
         [mus][0:a]sidechaincompress=threshold=0.02:ratio=8:attack=20:release=400[duck];\
         [0:a][duck]amix=inputs=2:duration=first:dropout_transition=0:normalize=0[out]"
    );
    let status = Command::new(ffmpeg_bin())
        .args(["-y", "-v", "error", "-i"]).arg(&narr)
        .arg("-i").arg(&mus)
        .args(["-filter_complex", &filter, "-map", "[out]",
               "-ar", "48000", "-ac", "1", "-sample_fmt", "s16"])
        .arg(&dst)
        .status()
        .map_err(|e| format!("ffmpeg tidak bisa dijalankan: {e}"))?;
    if !status.success() || !dst.exists() {
        return Err("Mixing musik gagal. Cek file musiknya (mp3/wav/m4a).".into());
    }
    Ok(serde_json::json!({
        "out": dst.to_string_lossy(),
        "duration_s": probe_duration(&dst).unwrap_or(0.0),
    }))
}

#[tauri::command]
pub fn process_audio(
    path: String,
    speed: f64,
    trim_silence: bool,
    loudnorm: bool,
    studio_eq: Option<bool>,
) -> Result<serde_json::Value, String> {
    let src = ensure_in_outputs(&path)?;
    let spd = speed.clamp(0.75, 1.5);
    let mut filters: Vec<String> = Vec::new();
    if trim_silence {
        filters.push(
            "silenceremove=start_periods=1:start_silence=0.1:start_threshold=-40dB:stop_periods=-1:stop_duration=0.35:stop_threshold=-40dB".into()
        );
    }
    if (spd - 1.0).abs() > 0.005 {
        filters.push(format!("atempo={spd:.2}"));
    }
    if studio_eq.unwrap_or(false) {
        filters.push(
            "highpass=f=80,equalizer=f=200:t=q:w=1.2:g=2.5,equalizer=f=3200:t=q:w=1.5:g=2.0,acompressor=threshold=-18dB:ratio=3:attack=10:release=120".into()
        );
    }
    if loudnorm {
        filters.push("loudnorm=I=-16:TP=-1.5:LRA=11".into());
    }
    if filters.is_empty() {
        return Err("Pilih kecepatan, Mic Studio EQ, atau potong hening terlebih dahulu.".into());
    }
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("audio");
    let dst = src.with_file_name(format!("{stem}-fx.wav"));
    let af = filters.join(",");
    let status = Command::new(ffmpeg_bin())
        .args(["-y", "-v", "error", "-i"])
        .arg(&src)
        .args(["-af", &af])
        .arg(&dst)
        .status()
        .map_err(|e| format!("ffmpeg tidak bisa dijalankan: {e}"))?;
    if !status.success() || !dst.exists() {
        return Err("Gagal memproses audio dengan ffmpeg.".into());
    }
    Ok(serde_json::json!({
        "out": dst.to_string_lossy(),
        "duration_s": probe_duration(&dst).unwrap_or(0.0),
    }))
}

#[tauri::command]
pub fn list_phonon_voices() -> Result<serde_json::Value, String> {
    let py = base_dir().join("ane-env/bin/python");
    if !py.exists() {
        return Ok(serde_json::json!([]));
    }
    let code = "import json, ptts; vs = [v for v in ptts.catalog_voices() if v.get('language') == 'en']; print(json.dumps([{'name': v['name'], 'description': v.get('description', '')} for v in vs]))";
    let mut cmd = Command::new(&py);
    cmd.args(["-c", code]);
    for k in ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy", "ALL_PROXY", "all_proxy"] {
        cmd.env_remove(k);
    }
    let out = cmd.output().map_err(|e| format!("Gagal membaca katalog Phonon: {e}"))?;
    if !out.status.success() {
        return Ok(serde_json::json!([]));
    }
    serde_json::from_slice(&out.stdout).map_err(|e| format!("Format katalog Phonon tidak valid: {e}"))
}

#[tauri::command]
pub fn list_loras() -> Vec<String> {
    let dir = base_dir().join("lora");
    let mut out = Vec::new();
    let has_weights = |p: &std::path::Path| {
        std::fs::read_dir(p)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| {
                let name = e.file_name().to_string_lossy().to_lowercase();
                name.ends_with(".safetensors") || name.ends_with(".ckpt") || name.ends_with(".pt")
            })
    };
    if dir.is_dir() {
        if has_weights(&dir) {
            out.push("default".into());
        }
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() && has_weights(&p) {
                    if let Some(n) = p.file_name().and_then(|x| x.to_str()) {
                        out.push(n.to_string());
                    }
                }
            }
        }
    }
    out
}

#[tauri::command]
pub fn concat_intro_outro(
    path: String,
    intro: Option<String>,
    outro: Option<String>,
) -> Result<serde_json::Value, String> {
    let main = ensure_in_outputs(&path)?;
    let mut inputs: Vec<PathBuf> = Vec::new();
    if let Some(i) = intro.filter(|s| !s.trim().is_empty()) {
        let p = PathBuf::from(&i);
        if !p.exists() { return Err("File intro tidak ditemukan.".into()); }
        inputs.push(p);
    }
    inputs.push(main.clone());
    if let Some(o) = outro.filter(|s| !s.trim().is_empty()) {
        let p = PathBuf::from(&o);
        if !p.exists() { return Err("File outro tidak ditemukan.".into()); }
        inputs.push(p);
    }
    if inputs.len() < 2 {
        return Err("Pilih file intro atau outro terlebih dahulu.".into());
    }
    let stem = main.file_stem().and_then(|s| s.to_str()).unwrap_or("full");
    let dst = main.with_file_name(format!("{stem}-intro-outro.wav"));
    let mut cmd = Command::new(ffmpeg_bin());
    cmd.args(["-y", "-v", "error"]);
    for p in &inputs {
        cmd.arg("-i").arg(p);
    }
    let n = inputs.len();
    let mut filter = String::new();
    for idx in 0..n {
        filter.push_str(&format!("[{idx}:a]aformat=sample_rates=44100:channel_layouts=mono[a{idx}];"));
    }
    for idx in 0..n {
        filter.push_str(&format!("[a{idx}]"));
    }
    filter.push_str(&format!("concat=n={n}:v=0:a=1[out]"));
    let status = cmd
        .args(["-filter_complex", &filter, "-map", "[out]"])
        .arg(&dst)
        .status()
        .map_err(|e| format!("ffmpeg tidak bisa dijalankan: {e}"))?;
    if !status.success() || !dst.exists() {
        return Err("Gagal menggabungkan intro/outro dengan ffmpeg.".into());
    }
    Ok(serde_json::json!({
        "out": dst.to_string_lossy(),
        "duration_s": probe_duration(&dst).unwrap_or(0.0),
    }))
}

#[tauri::command]
pub fn delete_output(path: String) -> Result<(), String> {
    let p = ensure_in_outputs(&path)?;
    if p == outputs_dir() {
        return Err("Tidak bisa menghapus folder outputs utama.".into());
    }
    if p.is_dir() {
        std::fs::remove_dir_all(&p).map_err(|e| format!("Gagal menghapus folder: {e}"))?;
    } else {
        std::fs::remove_file(&p).map_err(|e| format!("Gagal menghapus file: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_srt_time() {
        assert_eq!(srt_time(0.0), "00:00:00,000");
        assert_eq!(srt_time(65.432), "00:01:05,432");
        assert_eq!(srt_time(3661.5), "01:01:01,500");
    }

    #[test]
    fn test_split_chunks() {
        assert_eq!(split_chunks("  Halo   dunia. "), vec!["Halo dunia."]);
        let long = "Kalimat pertama cukup panjang. ".repeat(15);
        let chunks = split_chunks(&long);
        assert!(chunks.len() > 1);
        assert!(chunks.iter().all(|c| c.chars().count() <= 200));
    }
}

