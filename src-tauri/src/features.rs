// Fitur v0.6.0: karaoke, acting tags, timeline export, proyek & versi
// naskah, consent/provenance, model manager, update checker, watch folder.
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::{AppHandle, Manager};
use crate::audio::{probe_duration, srt_time};
use crate::paths::{base_dir, ensure_in_outputs, outputs_dir};
use crate::storage::{load_store, save_store};
use crate::workers::AppState;

// ---------- Acting tags ----------
#[derive(Debug, Clone, PartialEq)]
pub enum ActingPart {
    Pause(f64),
    Speech { text: String, style: Option<String> },
}

fn style_for_tag(tag: &str) -> Option<&'static str> {
    match tag {
        "bisik" | "whisper" => Some("berbisik pelan, intim, dekat mikrofon"),
        "tekanan" | "emphasis" => Some("penuh tekanan dan penekanan, tegas, berenergi"),
        "cepat" | "fast" => Some("bicara lebih cepat dan bersemangat"),
        "lambat" | "slow" => Some("bicara lebih lambat, tenang, jeda jelas"),
        "ceria" | "cheerful" => Some("nada ceria dan hangat"),
        "serius" | "serious" => Some("nada serius dan mantap"),
        "normal" | "reset" => Some(""),
        _ => None,
    }
}

/// Parse [jeda 0,5]/[pause 0.5] and style tags. Unknown [..] kept as text
/// (scene markers like [Hook] are handled earlier by the UI splitter).
pub fn parse_acting_tags(text: &str) -> Vec<ActingPart> {
    let mut parts: Vec<ActingPart> = Vec::new();
    let mut style: Option<String> = None;
    let mut rest = text;
    loop {
        let Some(open) = rest.find('[') else {
            push_speech(&mut parts, rest, &style);
            break;
        };
        let Some(close_rel) = rest[open..].find(']') else {
            push_speech(&mut parts, rest, &style);
            break;
        };
        let close = open + close_rel;
        let inner = rest[open + 1..close].trim().to_lowercase();
        let mut words = inner.split_whitespace();
        let head = words.next().unwrap_or("");
        let is_pause = head == "jeda" || head == "pause";
        let style_tag = style_for_tag(head);
        if !is_pause && style_tag.is_none() {
            // bukan acting tag: perlakukan sebagai teks biasa sampai ']'
            push_speech(&mut parts, &rest[..=close], &style);
            rest = &rest[close + 1..];
            continue;
        }
        push_speech(&mut parts, &rest[..open], &style);
        if is_pause {
            let secs: f64 = words.next().unwrap_or("0.5")
                .replace(',', ".").parse().unwrap_or(0.5);
            parts.push(ActingPart::Pause(secs.clamp(0.05, 10.0)));
        } else if let Some(s) = style_tag {
            style = if s.is_empty() { None } else { Some(s.to_string()) };
        }
        rest = &rest[close + 1..];
    }
    parts
}

fn push_speech(parts: &mut Vec<ActingPart>, text: &str, style: &Option<String>) {
    let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() { return; }
    if let Some(ActingPart::Speech { text: prev, style: ps }) = parts.last_mut() {
        if ps == style {
            prev.push(' ');
            prev.push_str(&t);
            return;
        }
    }
    parts.push(ActingPart::Speech { text: t, style: style.clone() });
}

pub fn strip_acting_tags(text: &str) -> String {
    parse_acting_tags(text).iter().filter_map(|p| match p {
        ActingPart::Speech { text, .. } => Some(text.clone()),
        ActingPart::Pause(_) => None,
    }).collect::<Vec<_>>().join(" ")
}

pub fn has_acting_tags(text: &str) -> bool {
    let parts = parse_acting_tags(text);
    parts.len() > 1 || matches!(parts.first(), Some(ActingPart::Pause(_)))
        || matches!(parts.first(), Some(ActingPart::Speech { style: Some(_), .. }))
}

// ---------- Provenance ----------
pub fn text_hash(text: &str) -> String {
    // FNV-1a 64-bit, cukup untuk sidik jari teks (bukan kriptografi).
    let mut h: u64 = 0xcbf29ce484222325;
    for b in text.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("fnv1a64:{h:016x}")
}

pub fn write_provenance(out: &Path, engine: &str, voice_slug: &str, text: &str, kind: &str) {
    let clean = strip_acting_tags(text);
    let data = serde_json::json!({
        "app": "NaraSuara",
        "app_version": env!("CARGO_PKG_VERSION"),
        "kind": kind,
        "engine": engine,
        "voice": voice_slug,
        "generated_at": chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%:z").to_string(),
        "text_hash": text_hash(&clean),
        "text_chars": clean.chars().count(),
        "note": "Suara hasil clone AI lokal (VoxCPM2). Bukan watermark audio; file ini catatan asal-usul.",
    });
    let sidecar = if out.is_dir() || out.extension().is_none() {
        out.join("provenance.json")
    } else {
        out.with_extension("provenance.json")
    };
    if let Some(parent) = sidecar.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&sidecar,
        serde_json::to_string_pretty(&data).unwrap_or_default());
}

pub fn voice_slug_from_ref(ref_path: Option<&str>) -> String {
    ref_path.and_then(|r| {
        let p = Path::new(r);
        p.parent()?.file_name()?.to_str().map(|s| s.to_string())
    }).unwrap_or_else(|| "utama".into())
}

// ---------- Karaoke ----------
fn ass_time(sec: f64) -> String {
    let cs = (sec.max(0.0) * 100.0).round() as i64;
    format!("{}:{:02}:{:02}.{:02}", cs / 360000, (cs / 6000) % 60, (cs / 100) % 60, cs % 100)
}

pub fn build_karaoke_ass(words: &[(String, f64, f64)], words_per_line: usize) -> String {
    let mut out = String::from(
        "[Script Info]\nTitle: NaraSuara Karaoke\nScriptType: v4.00+\nPlayResX: 1080\nPlayResY: 1920\n\n\
         [V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Karaoke,Arial,64,&H0000D7FF,&H00FFFFFF,&H00000000,&H64000000,-1,0,0,0,100,100,0,0,1,4,2,2,60,60,240,1\n\n\
         [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n");
    let wpl = words_per_line.clamp(1, 10);
    for line in words.chunks(wpl) {
        let start = line.first().map(|w| w.1).unwrap_or(0.0);
        let end = line.last().map(|w| w.2).unwrap_or(start);
        let mut text = String::new();
        for (w, s, e) in line {
            let cs = (((e - s).max(0.05)) * 100.0).round() as i64;
            text.push_str(&format!("{{\\k{cs}}}{} ", w.replace('{', "").replace('}', "")));
        }
        out.push_str(&format!("Dialogue: 0,{},{},Karaoke,,0,0,0,,{}\n",
            ass_time(start), ass_time(end.max(start + 0.1)), text.trim_end()));
    }
    out
}

pub fn build_word_srt(words: &[(String, f64, f64)]) -> String {
    let mut out = String::new();
    for (i, (w, s, e)) in words.iter().enumerate() {
        out.push_str(&format!("{}\n{} --> {}\n{}\n\n",
            i + 1, srt_time(*s), srt_time(e.max(s + 0.05)), w));
    }
    out
}

#[tauri::command]
pub async fn karaoke_export(path: String, words_per_line: Option<usize>)
    -> Result<serde_json::Value, String>
{
    let src = ensure_in_outputs(&path)?;
    if !src.is_file() {
        return Err("Pilih file audio hasil generate untuk karaoke.".into());
    }
    let python = base_dir().join("ane-env/bin/python");
    if !python.exists() {
        return Err("Engine ANE belum terpasang (ane-env untuk mlx-whisper tidak ditemukan).".into());
    }
    let script = r#"
import json, sys
import mlx_whisper
r = mlx_whisper.transcribe(sys.argv[1], path_or_hf_repo="mlx-community/whisper-base-mlx",
                           language="id", word_timestamps=True)
words = []
for seg in r.get("segments") or []:
    for w in seg.get("words") or []:
        t = (w.get("word") or "").strip()
        if t:
            words.append({"w": t, "s": float(w["start"]), "e": float(w["end"])})
print(json.dumps({"words": words}, ensure_ascii=False))
"#;
    let src2 = src.clone();
    let out = tauri::async_runtime::spawn_blocking(move || {
        Command::new(&python)
            .env("PATH", "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin")
            .args(["-c", script]).arg(&src2).output()
    }).await.map_err(|e| format!("Karaoke terputus: {e}"))?
        .map_err(|e| format!("Gagal menjalankan mlx-whisper: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let tail: String = err.lines().rev().take(2).collect::<Vec<_>>()
            .into_iter().rev().collect::<Vec<_>>().join(" ");
        return Err(format!("Karaoke gagal: {tail}"));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let last = stdout.lines().rev().find(|l| l.trim_start().starts_with('{'))
        .ok_or("Hasil transkrip kata tidak terbaca.")?;
    let v: serde_json::Value = serde_json::from_str(last)
        .map_err(|_| "Hasil transkrip kata tidak terbaca.".to_string())?;
    let words: Vec<(String, f64, f64)> = v.get("words").and_then(|w| w.as_array())
        .map(|arr| arr.iter().filter_map(|w| Some((
            w.get("w")?.as_str()?.to_string(),
            w.get("s")?.as_f64()?,
            w.get("e")?.as_f64()?,
        ))).collect()).unwrap_or_default();
    if words.is_empty() {
        return Err("Tidak ada kata terdeteksi di audio ini.".into());
    }
    let dir = src.parent().map(|p| p.to_path_buf()).unwrap_or_else(outputs_dir);
    let ass_path = dir.join("karaoke.ass");
    let srt_path = dir.join("karaoke-words.srt");
    std::fs::write(&ass_path, build_karaoke_ass(&words, words_per_line.unwrap_or(4)))
        .map_err(|e| format!("Gagal menyimpan karaoke.ass: {e}"))?;
    std::fs::write(&srt_path, build_word_srt(&words))
        .map_err(|e| format!("Gagal menyimpan karaoke-words.srt: {e}"))?;
    Ok(serde_json::json!({
        "ass": ass_path.to_string_lossy(),
        "srt": srt_path.to_string_lossy(),
        "words": words.len(),
        "duration_s": probe_duration(&src).unwrap_or(0.0),
        "last_word_end_s": words.last().map(|w| w.2).unwrap_or(0.0),
    }))
}

// ---------- Timeline export (FCPXML + markers.csv) ----------
pub fn parse_srt(text: &str) -> Vec<(f64, f64, String)> {
    let mut cues = Vec::new();
    for block in text.split("\n\n") {
        let lines: Vec<&str> = block.lines().collect();
        let Some(ti) = lines.iter().position(|l| l.contains("-->")) else { continue };
        let Some((a, b)) = lines[ti].split_once("-->") else { continue };
        let parse = |s: &str| -> Option<f64> {
            let s = s.trim().replace(',', ".");
            let mut it = s.split(':');
            let h: f64 = it.next()?.parse().ok()?;
            let m: f64 = it.next()?.parse().ok()?;
            let sec: f64 = it.next()?.parse().ok()?;
            Some(h * 3600.0 + m * 60.0 + sec)
        };
        if let (Some(start), Some(end)) = (parse(a), parse(b)) {
            cues.push((start, end, lines[ti + 1..].join(" ")));
        }
    }
    cues
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn build_fcpxml(dir_name: &str, cues: &[(f64, f64, String)],
                    scene_files: &[String], total_s: f64) -> String {
    let mut assets = String::new();
    let mut clips = String::new();
    for (i, (start, end, text)) in cues.iter().enumerate() {
        let file = scene_files.get(i).cloned()
            .unwrap_or_else(|| format!("scene-{:02}.wav", i + 1));
        let dur = (end - start).max(0.1);
        assets.push_str(&format!(
            "    <asset id=\"a{}\" name=\"{}\" src=\"file://./{}\" start=\"0s\" duration=\"{:.3}s\" hasAudio=\"1\" audioSources=\"1\" audioChannels=\"1\"/>\n",
            i + 1, xml_escape(&file), xml_escape(&file), dur));
        clips.push_str(&format!(
            "          <asset-clip name=\"{}\" ref=\"a{}\" offset=\"{:.3}s\" duration=\"{:.3}s\" start=\"0s\">\n            <marker start=\"0s\" duration=\"0.1s\" value=\"{}\"/>\n          </asset-clip>\n",
            xml_escape(&file), i + 1, start, dur, xml_escape(text)));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE fcpxml>\n<fcpxml version=\"1.10\">\n  <resources>\n    <format id=\"r1\" name=\"FFVideoFormat1080x1920\" frameDuration=\"1/30s\" width=\"1080\" height=\"1920\"/>\n{assets}  </resources>\n  <library>\n    <event name=\"NaraSuara\">\n      <project name=\"{}\">\n        <sequence format=\"r1\" duration=\"{:.3}s\" tcStart=\"0s\" tcFormat=\"NDF\">\n          <spine>\n{clips}          </spine>\n        </sequence>\n      </project>\n    </event>\n  </library>\n</fcpxml>\n",
        xml_escape(dir_name), total_s.max(0.1))
}

#[tauri::command]
pub fn timeline_export(dir: String) -> Result<serde_json::Value, String> {
    let d = ensure_in_outputs(&dir)?;
    if !d.is_dir() {
        return Err("Timeline export butuh folder naskah (scene + naskah.srt).".into());
    }
    let srt = std::fs::read_to_string(d.join("naskah.srt"))
        .map_err(|_| "naskah.srt tidak ditemukan di folder ini.".to_string())?;
    let cues = parse_srt(&srt);
    if cues.is_empty() {
        return Err("naskah.srt kosong / tidak terbaca.".into());
    }
    let scene_files: Vec<String> = (1..=cues.len())
        .map(|i| format!("scene-{i:02}.wav")).collect();
    let total = probe_duration(&d.join("full.wav"))
        .unwrap_or_else(|| cues.last().map(|c| c.1).unwrap_or(0.0));
    let name = d.file_name().and_then(|n| n.to_str()).unwrap_or("naskah");
    let fcpxml = build_fcpxml(name, &cues, &scene_files, total);
    let fcpxml_path = d.join("timeline.fcpxml");
    std::fs::write(&fcpxml_path, fcpxml)
        .map_err(|e| format!("Gagal menyimpan timeline.fcpxml: {e}"))?;
    let mut csv = String::from("scene,start_s,end_s,file,text\n");
    for (i, (a, b, text)) in cues.iter().enumerate() {
        let esc = text.replace('"', "\"\"");
        csv.push_str(&format!("{},{:.3},{:.3},{},\"{}\"\n",
            i + 1, a, b, scene_files[i], esc));
    }
    let csv_path = d.join("markers.csv");
    std::fs::write(&csv_path, csv)
        .map_err(|e| format!("Gagal menyimpan markers.csv: {e}"))?;
    Ok(serde_json::json!({
        "fcpxml": fcpxml_path.to_string_lossy(),
        "markers": csv_path.to_string_lossy(),
        "scenes": cues.len(), "duration_s": total,
    }))
}

// ---------- Proyek & versi naskah ----------
pub fn projects_store() -> serde_json::Value {
    let v = load_store("projects");
    if v.is_object() { v } else {
        serde_json::json!({"projects": [], "assignments": {}, "versions": []})
    }
}

#[tauri::command]
pub fn project_create(name: String) -> Result<serde_json::Value, String> {
    let name = name.trim().to_string();
    if name.is_empty() { return Err("Isi nama proyek/channel dulu.".into()); }
    let mut store = projects_store();
    let id = format!("p{}", chrono::Local::now().timestamp_millis());
    store["projects"].as_array_mut().unwrap()
        .push(serde_json::json!({"id": id, "name": name}));
    save_store("projects", &store)?;
    Ok(store)
}

#[tauri::command]
pub fn project_delete(id: String) -> Result<serde_json::Value, String> {
    let mut store = projects_store();
    if let Some(arr) = store["projects"].as_array_mut() {
        arr.retain(|p| p.get("id").and_then(|v| v.as_str()) != Some(id.as_str()));
    }
    if let Some(map) = store["assignments"].as_object_mut() {
        map.retain(|_, v| v.as_str() != Some(id.as_str()));
    }
    save_store("projects", &store)?;
    Ok(store)
}

#[tauri::command]
pub fn project_assign(output_name: String, project_id: String)
    -> Result<serde_json::Value, String>
{
    let mut store = projects_store();
    if project_id.is_empty() {
        if let Some(map) = store["assignments"].as_object_mut() {
            map.remove(&output_name);
        }
    } else {
        store["assignments"][&output_name] = serde_json::json!(project_id);
    }
    save_store("projects", &store)?;
    Ok(store)
}

#[tauri::command]
pub fn script_version_save(text: String, project_id: Option<String>)
    -> Result<serde_json::Value, String>
{
    if text.trim().is_empty() { return Err("Naskah kosong.".into()); }
    let mut store = projects_store();
    let versions = store["versions"].as_array_mut().unwrap();
    if versions.last().and_then(|v| v.get("text")).and_then(|t| t.as_str())
        == Some(text.as_str()) {
        return Ok(store); // tidak berubah, tidak perlu versi baru
    }
    versions.push(serde_json::json!({
        "id": format!("v{}", chrono::Local::now().timestamp_millis()),
        "at": chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        "project_id": project_id.unwrap_or_default(),
        "text": text,
    }));
    while versions.len() > 50 { versions.remove(0); }
    save_store("projects", &store)?;
    Ok(store)
}

// ---------- Model manager ----------
fn dir_size(path: &Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(p) = stack.pop() {
        if let Ok(meta) = std::fs::symlink_metadata(&p) {
            if meta.is_dir() {
                if let Ok(entries) = std::fs::read_dir(&p) {
                    stack.extend(entries.flatten().map(|e| e.path()));
                }
            } else if meta.file_type().is_symlink() {
                // model HF berupa symlink ke blobs: hitung ukuran target
                total += std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            } else {
                total += meta.len();
            }
        }
    }
    total
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
}

pub fn component_paths() -> Vec<(&'static str, &'static str, PathBuf, bool)> {
    // (id, label, path, deletable)
    vec![
        ("ane-cache", "Model ANE (cache tinkerbox)", home().join("Library/Caches/tinkerbox-ane"), true),
        ("ane-env", "Engine ANE (venv + mlx-whisper)", base_dir().join("ane-env"), true),
        ("rust-bin", "Engine Cepat Rust/Metal (binary)", base_dir().join("bin/voxcpm"), true),
        ("rust-model", "Model Rust/Metal (mlx-community 8-bit)",
            home().join(".cache/huggingface/hub/models--mlx-community--VoxCPM2-8bit"), true),
        ("pytorch-venv", "Engine PyTorch (venv)", base_dir().join(".venv"), true),
        ("pytorch-model", "Model PyTorch VoxCPM2 (HF cache)",
            home().join(".cache/huggingface/hub/models--openbmb--VoxCPM2"), true),
        ("whisper-model", "Model transkrip Whisper base",
            home().join(".cache/huggingface/hub/models--mlx-community--whisper-base-mlx"), true),
        ("voices", "Pustaka suara (tidak dihapus dari sini)", base_dir().join("voices"), false),
        ("outputs", "Hasil generate (tidak dihapus dari sini)", outputs_dir(), false),
        ("dummy-test", "Komponen uji (dummy)", base_dir().join(".model-manager-test"), true),
    ]
}

#[tauri::command]
pub fn model_manager_info() -> serde_json::Value {
    let items: Vec<serde_json::Value> = component_paths().iter().map(|(id, label, path, del)| {
        serde_json::json!({
            "id": id, "label": label, "path": path.to_string_lossy(),
            "exists": path.exists(),
            "size_bytes": if path.exists() { dir_size(path) } else { 0 },
            "deletable": del,
        })
    }).collect();
    serde_json::json!({
        "items": items,
        "data_dir": base_dir().to_string_lossy(),
        "data_dir_bytes": dir_size(&base_dir()),
    })
}

#[tauri::command]
pub fn delete_component(id: String, force: Option<bool>) -> Result<serde_json::Value, String> {
    let (_, label, path, deletable) = component_paths().into_iter()
        .find(|(cid, _, _, _)| *cid == id)
        .ok_or("Komponen tidak dikenal.")?;
    if !deletable {
        return Err(format!("{label} tidak boleh dihapus dari Model Manager."));
    }
    // ANE adalah engine default: butuh konfirmasi ekstra (force).
    if (id == "ane-cache" || id == "ane-env") && !force.unwrap_or(false) {
        return Err("ANE adalah engine default. Hapus hanya jika kamu yakin — \
                    konfirmasi sekali lagi untuk melanjutkan.".into());
    }
    if !path.exists() {
        return Err(format!("{label} memang tidak ada."));
    }
    let freed = dir_size(&path);
    if path.is_dir() {
        std::fs::remove_dir_all(&path)
    } else {
        std::fs::remove_file(&path)
    }.map_err(|e| format!("Gagal menghapus {label}: {e}"))?;
    Ok(serde_json::json!({"deleted": id, "freed_bytes": freed}))
}

// ---------- Update checker ----------
pub fn version_newer(latest: &str, current: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.trim().trim_start_matches('v').split('.')
            .map(|p| p.chars().take_while(|c| c.is_ascii_digit())
                .collect::<String>().parse().unwrap_or(0)).collect()
    };
    let (a, b) = (parse(latest), parse(current));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y { return x > y; }
    }
    false
}

#[tauri::command]
pub async fn check_update(repo: String) -> Result<serde_json::Value, String> {
    let repo = repo.trim().to_string();
    let current = env!("CARGO_PKG_VERSION");
    if repo.is_empty() {
        return Ok(serde_json::json!({
            "configured": false, "current": current,
            "message": "Repo GitHub belum diatur (NaraSuara belum dipublish). Isi slug owner/repo di Pengaturan setelah repo dibuat.",
        }));
    }
    if !repo.chars().all(|c| c.is_ascii_alphanumeric() || "-_/.".contains(c))
        || repo.matches('/').count() != 1 || repo.contains("..") {
        return Err("Format repo harus owner/repo.".into());
    }
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let out = tauri::async_runtime::spawn_blocking(move || {
        Command::new("/usr/bin/curl")
            .args(["-fsSL", "--max-time", "10",
                   "-H", "Accept: application/vnd.github+json", &url])
            .output()
    }).await.map_err(|e| format!("Cek update terputus: {e}"))?
        .map_err(|e| format!("curl gagal: {e}"))?;
    if !out.status.success() {
        return Err("Tidak bisa mengambil rilis terbaru (repo tidak ditemukan / belum ada release / offline).".into());
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|_| "Respons GitHub tidak terbaca.".to_string())?;
    let tag = v.get("tag_name").and_then(|t| t.as_str()).unwrap_or("").to_string();
    Ok(serde_json::json!({
        "configured": true, "current": current, "latest": tag,
        "update_available": version_newer(&tag, current),
        "url": v.get("html_url").and_then(|u| u.as_str()).unwrap_or(""),
    }))
}

// ---------- Watch folder ----------
pub fn watch_settings() -> (bool, PathBuf) {
    let s = load_store("settings");
    let enabled = s.get("watch_enabled").and_then(|v| v.as_bool()).unwrap_or(false);
    let dir = s.get("watch_dir").and_then(|v| v.as_str())
        .filter(|d| !d.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| base_dir().join("watch"));
    (enabled, dir)
}

pub fn split_watch_scenes(text: &str) -> Vec<String> {
    text.split("\n\n").map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty()).collect()
}

/// Thread polling watch folder: file .txt baru -> generate naskah (ANE,
/// suara default) berurutan, lalu pindah ke watch/done + notifikasi.
/// File yang gagal karena app sibuk dicoba lagi di poll berikutnya.
pub fn start_watch_thread(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(5));
        let (enabled, dir) = watch_settings();
        if !enabled { continue; }
        let _ = std::fs::create_dir_all(dir.join("done"));
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path())
            .filter(|p| p.is_file()
                && p.extension().and_then(|x| x.to_str()) == Some("txt"))
            .collect();
        files.sort();
        for file in files {
            // klaim file agar tidak diproses dua kali
            let claimed = file.with_extension("txt.processing");
            if std::fs::rename(&file, &claimed).is_err() { continue; }
            let text = std::fs::read_to_string(&claimed).unwrap_or_default();
            let scenes = split_watch_scenes(&text);
            if scenes.is_empty() {
                let _ = std::fs::rename(&claimed, &file);
                continue;
            }
            let voices = crate::voices::list_voices();
            let voice = voices.iter().find(|v| v.is_default).or(voices.first());
            let segments: Vec<serde_json::Value> = scenes.iter().map(|t| {
                serde_json::json!({
                    "text": t, "control": "",
                    "ref": voice.map(|v| v.ref_path.clone()),
                    "prompt_text": serde_json::Value::Null,
                })
            }).collect();
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
            let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("watch");
            let out_dir = outputs_dir().join(format!("naskah-watch-{stem}-{stamp}"));
            let state = app.state::<AppState>();
            let result = tauri::async_runtime::block_on(
                crate::workers::segments_to_dir(
                    &app, &state, serde_json::json!(segments),
                    "clone".into(), Some("ane".into()), out_dir.clone()));
            match result {
                Ok(_) => {
                    let done_name = format!("{stem}-{stamp}.txt");
                    let _ = std::fs::rename(&claimed, dir.join("done").join(&done_name));
                    crate::storage::notify("NaraSuara".into(),
                        format!("Watch folder selesai: {stem}"));
                }
                Err(e) => {
                    // kembalikan nama asli; poll berikutnya mencoba lagi
                    // (mis. saat app sedang generate manual).
                    let _ = std::fs::rename(&claimed, &file);
                    eprintln!("[watch] {stem} gagal, dicoba lagi nanti: {e}");
                    break;
                }
            }
        }
    });
}

#[tauri::command]
pub async fn export_karaoke_video(path: String) -> Result<serde_json::Value, String> {
    let src = ensure_in_outputs(&path)?;
    let parent = src.parent().ok_or("Folder audio tidak valid.")?.to_path_buf();
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("audio");
    let ass_path = parent.join("karaoke.ass");
    if !ass_path.exists() {
        karaoke_export(path.clone(), Some(4)).await?;
    }
    if !ass_path.exists() {
        return Err("File karaoke.ass gagal dibuat.".into());
    }
    let dst = parent.join(format!("{stem}-shorts.mp4"));
    let ass_esc = ass_path
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace(':', "\\:")
        .replace('\'', "\\'");
    let vf = format!("ass='{ass_esc}'");
    let src_c = src.clone();
    let dst_c = dst.clone();
    let status = tauri::async_runtime::spawn_blocking(move || {
        Command::new(crate::paths::ffmpeg_bin())
            .args([
                "-y", "-v", "error",
                "-f", "lavfi", "-i", "color=c=#111110:s=1080x1920:r=30",
                "-i",
            ])
            .arg(&src_c)
            .args([
                "-vf", &vf,
                "-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p",
                "-c:a", "aac", "-b:a", "192k",
                "-shortest",
            ])
            .arg(&dst_c)
            .status()
    })
    .await
    .map_err(|e| format!("Task gagal: {e}"))?
    .map_err(|e| format!("ffmpeg tidak bisa dijalankan: {e}"))?;

    if !status.success() || !dst.exists() {
        return Err("Gagal merender video MP4 karaoke dengan ffmpeg.".into());
    }
    Ok(serde_json::json!({ "out": dst.to_string_lossy() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acting_tags_parse() {
        let parts = parse_acting_tags("Halo [jeda 0,5] dunia [bisik] rahasia [normal] biasa");
        assert_eq!(parts.len(), 5);
        assert_eq!(parts[1], ActingPart::Pause(0.5));
        match &parts[3] {
            ActingPart::Speech { text, style } => {
                assert_eq!(text, "rahasia");
                assert!(style.as_ref().unwrap().contains("berbisik"));
            }
            _ => panic!("expected speech"),
        }
        assert_eq!(strip_acting_tags("Halo [jeda 1] [tekanan] dunia"), "Halo dunia");
        // marker scene bukan acting tag
        assert_eq!(strip_acting_tags("[Hook] Halo"), "[Hook] Halo");
        assert!(has_acting_tags("[pause 0.25] Hai"));
        assert!(!has_acting_tags("Hai biasa"));
    }

    #[test]
    fn karaoke_ass_and_srt() {
        let words = vec![
            ("Halo".into(), 0.0, 0.4), ("dunia".into(), 0.4, 0.9),
            ("baru".into(), 0.9, 1.3),
        ];
        let ass = build_karaoke_ass(&words, 2);
        assert!(ass.contains("{\\k40}Halo"));
        assert!(ass.contains("Dialogue: 0,0:00:00.00,0:00:00.90"));
        let srt = build_word_srt(&words);
        assert!(srt.contains("00:00:00,400 --> 00:00:00,900\ndunia"));
    }

    #[test]
    fn fcpxml_and_srt_parse() {
        let cues = parse_srt("1\n00:00:00,000 --> 00:00:02,000\nHalo & dunia\n\n2\n00:00:02,350 --> 00:00:04,000\nScene dua\n");
        assert_eq!(cues.len(), 2);
        let xml = build_fcpxml("naskah-x", &cues,
            &["scene-01.wav".into(), "scene-02.wav".into()], 4.0);
        assert!(xml.contains("offset=\"2.350s\""));
        assert!(xml.contains("Halo &amp; dunia"));
    }

    #[test]
    fn version_compare() {
        assert!(version_newer("v0.7.0", "0.6.0"));
        assert!(!version_newer("v0.6.0", "0.6.0"));
        assert!(!version_newer("0.5.9", "0.6.0"));
    }

    #[test]
    fn watch_split() {
        assert_eq!(split_watch_scenes("Satu.\n\nDua.\n\n\nTiga.").len(), 3);
    }
}
