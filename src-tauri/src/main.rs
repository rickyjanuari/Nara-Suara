#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Serialize;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

/// Data directory: engines, voice library, outputs.
/// Override with NARASUARA_DATA_DIR; default keeps the legacy
/// ~/voxcpm-ricky location so existing installs keep working.
fn base_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("NARASUARA_DATA_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join("voxcpm-ricky")
}

fn outputs_dir() -> PathBuf {
    base_dir().join("outputs")
}

struct Worker {
    child: Child,
    stdin: ChildStdin,
}

struct AppState {
    worker: Mutex<Option<Worker>>,
    ane_worker: Mutex<Option<Worker>>,
    pending: Mutex<Option<Sender<Result<serde_json::Value, String>>>>,
    fast_pid: Mutex<Option<u32>>,
    worker_last_activity: Mutex<Option<Instant>>,
    ane_last_activity: Mutex<Option<Instant>>,
    idle_unload_secs: u64,
    recording: Mutex<Option<(Child, PathBuf)>>,
    api_running: std::sync::atomic::AtomicBool,
}

/// SUARA_IDLE_UNLOAD_SECS: default 600 (10 minutes), 0 disables,
/// invalid values fall back to 600.
fn idle_unload_secs() -> u64 {
    match std::env::var("SUARA_IDLE_UNLOAD_SECS") {
        Ok(v) => v.trim().parse::<u64>().unwrap_or(600),
        Err(_) => 600,
    }
}

impl Default for AppState {
    fn default() -> Self {
        AppState {
            worker: Mutex::new(None),
            ane_worker: Mutex::new(None),
            pending: Mutex::new(None),
            fast_pid: Mutex::new(None),
            worker_last_activity: Mutex::new(None),
            ane_last_activity: Mutex::new(None),
            idle_unload_secs: idle_unload_secs(),
            recording: Mutex::new(None),
            api_running: std::sync::atomic::AtomicBool::new(false),
        }
    }
}

fn touch_activity(state: &AppState, ane: bool) {
    let slot = if ane { &state.ane_last_activity } else { &state.worker_last_activity };
    *slot.lock().unwrap() = Some(Instant::now());
}

fn clear_activity(state: &AppState, ane: bool) {
    let slot = if ane { &state.ane_last_activity } else { &state.worker_last_activity };
    *slot.lock().unwrap() = None;
}

/// Kill persistent workers idle for >= idle_unload_secs. Never runs while a
/// generation is pending; re-checks pending + elapsed after taking the slot
/// lock so a just-started request can never be killed.
fn reap_idle_workers(state: &AppState) {
    let secs = state.idle_unload_secs;
    if secs == 0 || state.pending.lock().unwrap().is_some() {
        return;
    }
    let limit = Duration::from_secs(secs);
    for (ane, slot, last) in [
        (false, &state.worker, &state.worker_last_activity),
        (true, &state.ane_worker, &state.ane_last_activity),
    ] {
        let idle_long_enough = last.lock().unwrap()
            .map(|t| t.elapsed() >= limit).unwrap_or(false);
        if !idle_long_enough {
            continue;
        }
        let mut guard = slot.lock().unwrap();
        if guard.is_none() || state.pending.lock().unwrap().is_some() {
            continue;
        }
        let still_idle = last.lock().unwrap()
            .map(|t| t.elapsed() >= limit).unwrap_or(false);
        if !still_idle {
            continue;
        }
        if let Some(mut w) = guard.take() {
            let _ = w.child.kill();
            let _ = w.child.wait();
        }
        clear_activity(state, ane);
    }
}

#[tauri::command]
fn worker_status(state: State<AppState>) -> serde_json::Value {
    let secs = state.idle_unload_secs;
    let info = |slot: &Mutex<Option<Worker>>, last: &Mutex<Option<Instant>>| {
        let running = slot.lock().unwrap().is_some();
        let idle_secs = last.lock().unwrap().map(|t| t.elapsed().as_secs());
        let unload_in = if running && secs > 0 {
            idle_secs.map(|i| secs.saturating_sub(i))
        } else { None };
        serde_json::json!({
            "running": running, "idle_secs": idle_secs, "unload_in_secs": unload_in,
        })
    };
    serde_json::json!({
        "busy": state.pending.lock().unwrap().is_some(),
        "idle_unload_secs": secs,
        "ane": info(&state.ane_worker, &state.ane_last_activity),
        "pytorch": info(&state.worker, &state.worker_last_activity),
    })
}

fn finish_pending(state: &AppState, result: Result<serde_json::Value, String>) {
    if let Some(tx) = state.pending.lock().unwrap().take() {
        let _ = tx.send(result);
    }
}

fn ensure_worker(app: &AppHandle, state: &State<AppState>, ane: bool) -> Result<(), String> {
    let mut guard = if ane {
        state.ane_worker.lock().unwrap()
    } else {
        state.worker.lock().unwrap()
    };
    if let Some(w) = guard.as_mut() {
        match w.child.try_wait() {
            Ok(None) => return Ok(()),
            _ => *guard = None, // worker died; respawn below
        }
    }
    let base = base_dir();
    let (python, script, log_name) = if ane {
        (base.join("ane-env/bin/python"), base.join("ane_worker.py"), "ane-worker.log")
    } else {
        (base.join(".venv/bin/python"), base.join("worker.py"), "worker.log")
    };
    if !python.exists() || !script.exists() {
        return Err(format!(
            "Engine {} tidak ditemukan di {}. Pakai engine lain, atau pastikan folder voxcpm-ricky masih ada.",
            if ane { "ANE" } else { "PyTorch" },
            base.display()
        ));
    }
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(base.join(log_name))
        .map_err(|e| format!("Tidak bisa membuka worker.log: {e}"))?;
    let mut child = Command::new(&python)
        .arg(&script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(log))
        .spawn()
        .map_err(|e| format!("Gagal menjalankan worker Python: {e}"))?;
    let stdin = child.stdin.take().ok_or("Stdin worker tidak tersedia.")?;
    let stdout = child.stdout.take().ok_or("Stdout worker tidak tersedia.")?;

    let app2 = app.clone();
    std::thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines() {
            let Ok(line) = line else { break };
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            match serde_json::from_str::<serde_json::Value>(line) {
                Ok(v) => {
                    let _ = app2.emit("worker-event", &v);
                    let st = app2.state::<AppState>();
                    touch_activity(&st, ane);
                    match v.get("type").and_then(|t| t.as_str()) {
                        Some("done") => finish_pending(&st, Ok(v.clone())),
                        Some("error") => {
                            let msg = v
                                .get("msg")
                                .and_then(|m| m.as_str())
                                .unwrap_or("Worker melaporkan error.")
                                .to_string();
                            finish_pending(&st, Err(msg));
                        }
                        _ => {}
                    }
                }
                Err(_) => {
                    let _ = app2.emit(
                        "worker-event",
                        serde_json::json!({"type": "status", "msg": line}),
                    );
                }
            }
        }
        // Worker exited (crash, stop, or idle auto-unload).
        let st = app2.state::<AppState>();
        if ane {
            *st.ane_worker.lock().unwrap() = None;
        } else {
            *st.worker.lock().unwrap() = None;
        }
        clear_activity(&st, ane);
        finish_pending(
            &st,
            Err("Worker berhenti di tengah jalan. Coba generate lagi — model akan dimuat ulang.".into()),
        );
        let _ = app2.emit(
            "worker-event",
            serde_json::json!({"type": "worker-exited"}),
        );
    });

    *guard = Some(Worker { child, stdin });
    drop(guard);
    touch_activity(state, ane);
    Ok(())
}

async fn send_request(
    app: &AppHandle,
    state: &State<'_, AppState>,
    req: serde_json::Value,
    ane: bool,
) -> Result<serde_json::Value, String> {
    if state.pending.lock().unwrap().is_some() {
        return Err("Masih ada proses generate yang berjalan.".into());
    }
    touch_activity(state, ane);
    let (tx, rx) = channel::<Result<serde_json::Value, String>>();
    *state.pending.lock().unwrap() = Some(tx);
    if let Err(e) = ensure_worker(app, state, ane) {
        *state.pending.lock().unwrap() = None;
        return Err(e);
    }
    {
        let mut guard = if ane {
            state.ane_worker.lock().unwrap()
        } else {
            state.worker.lock().unwrap()
        };
        let w = guard.as_mut().ok_or("Worker tidak berjalan.")?;
        writeln!(w.stdin, "{req}")
            .and_then(|_| w.stdin.flush())
            .map_err(|e| {
                *state.pending.lock().unwrap() = None;
                format!("Gagal mengirim permintaan ke worker: {e}")
            })?;
    }
    let result = tauri::async_runtime::spawn_blocking(move || {
        rx.recv()
            .unwrap_or_else(|_| Err("Proses generate terputus.".into()))
    })
    .await
    .map_err(|e| format!("Proses generate terputus: {e}"))?;
    touch_activity(state, ane);
    result
}


// ---------- Engine Cepat (voxcpm-rs, Rust/Metal) ----------

fn fast_bin() -> PathBuf {
    base_dir().join("bin/voxcpm")
}

fn split_chunks(text: &str) -> Vec<String> {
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

fn read_wav_pcm(path: &std::path::Path) -> Result<(Vec<i16>, u32), String> {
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

fn write_wav_pcm(path: &std::path::Path, samples: &[i16], sr: u32) -> Result<(), String> {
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

fn emit_event(app: &AppHandle, v: serde_json::Value) {
    let _ = app.emit("worker-event", &v);
}

#[allow(clippy::too_many_arguments)]
fn gen_fast_audio(
    app: &AppHandle,
    state: &AppState,
    text: &str,
    mode: &str,
    control: &str,
    ref_path: Option<&str>,
    prompt_text: Option<&str>,
    seed_base: u64,
    scene: Option<(usize, usize)>,
) -> Result<(Vec<i16>, u32), String> {
    let bin = fast_bin();
    if !bin.exists() {
        return Err("Engine Cepat belum terpasang (bin/voxcpm tidak ditemukan). Pakai engine Kualitas Maksimum.".into());
    }
    let default_ref = base_dir().join("voices/utama/ref.wav");
    let ref_owned;
    let ref_path = match ref_path {
        Some(r) if !r.is_empty() => r,
        _ => {
            ref_owned = default_ref.to_string_lossy().to_string();
            &ref_owned
        }
    };
    let chunks = split_chunks(text);
    let total = chunks.len();
    let mut parts: Vec<i16> = Vec::new();
    let mut sr_out = 48000u32;
    for (i, chunk) in chunks.iter().enumerate() {
        let i1 = i + 1;
        let mut ev = serde_json::json!({"type": "progress", "chunk": i1, "total": total});
        let msg = match scene {
            Some((sc, tot)) => {
                ev["scene"] = sc.into();
                ev["total_scenes"] = tot.into();
                format!("Generate scene {sc} dari {tot}{}… (engine Cepat)",
                    if total > 1 { format!(", bagian {i1} dari {total}") } else { String::new() })
            }
            None => format!("Generate bagian {i1} dari {total}… (engine Cepat)"),
        };
        emit_event(app, ev);
        emit_event(app, serde_json::json!({"type": "status", "msg": msg}));

        let tmp = outputs_dir().join(format!(".tmp-fast-{}-{i1}.wav", std::process::id()));
        let mut cmd = Command::new(&bin);
        cmd.arg("speak").arg(chunk).arg("--local")
            .arg("--seed").arg((seed_base + i1 as u64).to_string())
            .arg("-o").arg(&tmp)
            .stdout(Stdio::piped()).stderr(Stdio::piped());
        match mode {
            "design" => {
                let desc = if control.is_empty() {
                    "Suara pria Indonesia dewasa, hangat dan jelas"
                } else { control };
                cmd.arg("--instruct").arg(desc);
            }
            "ultimate" => {
                let transcript = prompt_text.filter(|t| !t.trim().is_empty());
                cmd.arg("--ref-audio").arg(ref_path);
                if let Some(t) = transcript {
                    cmd.arg("--prompt-audio").arg(ref_path).arg("--prompt-text").arg(t);
                }
                if !control.is_empty() {
                    cmd.arg("--instruct").arg(control);
                }
            }
            _ => {
                cmd.arg("--ref-audio").arg(ref_path);
                if !control.is_empty() {
                    cmd.arg("--instruct").arg(control);
                }
            }
        }
        let child = cmd.spawn()
            .map_err(|e| format!("Gagal menjalankan engine Cepat: {e}"))?;
        *state.fast_pid.lock().unwrap() = Some(child.id());
        let output = child.wait_with_output();
        *state.fast_pid.lock().unwrap() = None;
        let output = output.map_err(|e| format!("Engine Cepat terputus: {e}"))?;
        if !output.status.success() {
            let _ = std::fs::remove_file(&tmp);
            let err = String::from_utf8_lossy(&output.stderr);
            let tail: String = err.lines().rev().take(3).collect::<Vec<_>>()
                .into_iter().rev().collect::<Vec<_>>().join(" ");
            if output.status.code().is_none() {
                return Err("Generate dihentikan.".into());
            }
            return Err(format!("Engine Cepat gagal: {tail}"));
        }
        let (samples, sr) = read_wav_pcm(&tmp)?;
        let _ = std::fs::remove_file(&tmp);
        sr_out = sr;
        if i > 0 {
            parts.extend(std::iter::repeat(0i16).take((sr as f64 * 0.25) as usize));
        }
        parts.extend(samples);
    }
    Ok((parts, sr_out))
}

fn srt_time(sec: f64) -> String {
    let ms = (sec * 1000.0).round() as i64;
    format!("{:02}:{:02}:{:02},{:03}",
        ms / 3600000, (ms / 60000) % 60, (ms / 1000) % 60, ms % 1000)
}

fn begin_fast(state: &AppState) -> Result<(), String> {
    if state.pending.lock().unwrap().is_some() || state.fast_pid.lock().unwrap().is_some() {
        return Err("Masih ada proses generate yang berjalan.".into());
    }
    let (tx, _rx) = channel::<Result<serde_json::Value, String>>();
    *state.pending.lock().unwrap() = Some(tx);
    Ok(())
}

fn end_fast(state: &AppState) {
    *state.pending.lock().unwrap() = None;
    *state.fast_pid.lock().unwrap() = None;
}

async fn generate_to_file(
    app: &AppHandle,
    state: &State<'_, AppState>,
    text: String,
    mode: String,
    control: String,
    ref_path: Option<String>,
    prompt_text: Option<String>,
    engine: Option<String>,
    out: PathBuf,
) -> Result<serde_json::Value, String> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("Tulis dulu teks yang mau dibacakan.".into());
    }
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Tidak bisa membuat folder outputs: {e}"))?;
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    if engine.as_deref() == Some("fast") {
        begin_fast(state)?;
        let app2 = app.clone();
        let out2 = out.clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            let st = app2.state::<AppState>();
            let r = gen_fast_audio(&app2, &st, &text, &mode, control.trim(),
                ref_path.as_deref(), prompt_text.as_deref(), 42, None)
                .and_then(|(samples, sr)| {
                    write_wav_pcm(&out2, &samples, sr)?;
                    Ok(serde_json::json!({
                        "type": "done", "out": out2.to_string_lossy(),
                        "duration_s": (samples.len() as f64 / sr as f64 * 100.0).round() / 100.0,
                    }))
                });
            if let Ok(v) = &r {
                emit_event(&app2, v.clone());
            }
            r
        }).await.map_err(|e| format!("Proses generate terputus: {e}"))?;
        end_fast(state);
        return result;
    }
    let req = serde_json::json!({
        "id": stamp, "text": text, "mode": mode, "control": control,
        "out": out.to_string_lossy(), "ref": ref_path, "prompt_text": prompt_text,
    });
    send_request(app, state, req, engine.as_deref() == Some("ane")).await
}

#[tauri::command]
async fn generate(
    app: AppHandle,
    state: State<'_, AppState>,
    text: String,
    mode: String,
    control: String,
    ref_path: Option<String>,
    prompt_text: Option<String>,
    engine: Option<String>,
) -> Result<serde_json::Value, String> {
    std::fs::create_dir_all(outputs_dir())
        .map_err(|e| format!("Tidak bisa membuat folder outputs: {e}"))?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let out = outputs_dir().join(format!("suara-{stamp}.wav"));
    generate_to_file(&app, &state, text, mode.clone(), control, ref_path, prompt_text, engine, out).await
}

async fn segments_to_dir(
    app: &AppHandle,
    state: &State<'_, AppState>,
    segments: serde_json::Value,
    mode: String,
    engine: Option<String>,
    out_dir: PathBuf,
) -> Result<serde_json::Value, String> {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| format!("Tidak bisa membuat folder naskah: {e}"))?;
    if engine.as_deref() == Some("fast") {
        begin_fast(state)?;
        let app2 = app.clone();
        let out_dir2 = out_dir.clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            let st = app2.state::<AppState>();
            let segs = segments.as_array().cloned().unwrap_or_default();
            if segs.is_empty() {
                return Err("Tidak ada scene untuk di-generate.".to_string());
            }
            let mut scene_infos: Vec<serde_json::Value> = Vec::new();
            let mut parts: Vec<i16> = Vec::new();
            let mut cues: Vec<(f64, f64, String)> = Vec::new();
            let mut offset = 0.0f64;
            let mut sr_out = 48000u32;
            for (idx, seg) in segs.iter().enumerate() {
                let idx1 = idx + 1;
                let text = seg.get("text").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                if text.is_empty() {
                    return Err(format!("Scene {idx1} kosong."));
                }
                let (samples, sr) = gen_fast_audio(&app2, &st, &text, &mode,
                    seg.get("control").and_then(|v| v.as_str()).unwrap_or("").trim(),
                    seg.get("ref").and_then(|v| v.as_str()),
                    seg.get("prompt_text").and_then(|v| v.as_str()),
                    42 + idx1 as u64 * 100, Some((idx1, segs.len())))?;
                sr_out = sr;
                let fname = format!("scene-{idx1:02}.wav");
                write_wav_pcm(&out_dir2.join(&fname), &samples, sr)?;
                let dur = samples.len() as f64 / sr as f64;
                scene_infos.push(serde_json::json!({
                    "file": fname, "duration_s": (dur * 100.0).round() / 100.0,
                }));
                cues.push((offset, offset + dur, text));
                offset += dur + 0.35;
                if idx > 0 {
                    parts.extend(std::iter::repeat(0i16).take((sr as f64 * 0.35) as usize));
                }
                parts.extend(samples);
            }
            let full_path = out_dir2.join("full.wav");
            write_wav_pcm(&full_path, &parts, sr_out)?;
            let mut srt = String::new();
            for (i, (a, b, text)) in cues.iter().enumerate() {
                srt.push_str(&format!("{}\n{} --> {}\n{}\n\n",
                    i + 1, srt_time(*a), srt_time(*b), text));
            }
            std::fs::write(out_dir2.join("naskah.srt"), srt)
                .map_err(|e| format!("Gagal menyimpan SRT: {e}"))?;
            let v = serde_json::json!({
                "type": "done", "out": full_path.to_string_lossy(),
                "out_dir": out_dir2.to_string_lossy(), "scenes": scene_infos,
                "duration_s": (parts.len() as f64 / sr_out as f64 * 100.0).round() / 100.0,
            });
            emit_event(&app2, v.clone());
            Ok(v)
        }).await.map_err(|e| format!("Proses generate terputus: {e}"))?;
        end_fast(state);
        return result;
    }
    let req = serde_json::json!({
        "id": stamp, "type": "segments", "mode": mode,
        "segments": segments, "out_dir": out_dir.to_string_lossy(),
    });
    send_request(app, state, req, engine.as_deref() == Some("ane")).await
}


#[tauri::command]
async fn generate_segments(
    app: AppHandle,
    state: State<'_, AppState>,
    segments: serde_json::Value,
    mode: String,
    engine: Option<String>,
) -> Result<serde_json::Value, String> {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let out_dir = outputs_dir().join(format!("naskah-{stamp}"));
    segments_to_dir(&app, &state, segments, mode, engine, out_dir).await
}

#[tauri::command]
fn stop(state: State<AppState>) -> Result<(), String> {
    if let Some(pid) = state.fast_pid.lock().unwrap().take() {
        let _ = Command::new("/bin/kill").arg(pid.to_string()).status();
    }
    for slot in [&state.worker, &state.ane_worker] {
        let mut guard = slot.lock().unwrap();
        if let Some(mut w) = guard.take() {
            let _ = w.child.kill();
            let _ = w.child.wait();
        }
    }
    clear_activity(&state, false);
    clear_activity(&state, true);
    finish_pending(
        &state,
        Err("Generate dihentikan. Generate berikutnya akan memuat ulang model.".into()),
    );
    Ok(())
}

#[derive(Serialize)]
struct OutputItem {
    name: String,
    path: String,
    dir: Option<String>,
    modified_ms: i64,
    size: u64,
}

#[tauri::command]
fn list_outputs() -> Vec<OutputItem> {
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
fn read_audio_base64(path: String) -> Result<String, String> {
    let dir = outputs_dir()
        .canonicalize()
        .map_err(|_| "Folder outputs belum ada.".to_string())?;
    let p = PathBuf::from(&path)
        .canonicalize()
        .map_err(|_| "File audio tidak ditemukan.".to_string())?;
    let rec_dir = base_dir().join("recordings");
    let rec_canon = rec_dir.canonicalize().unwrap_or(rec_dir);
    if !p.starts_with(&dir) && !p.starts_with(&rec_canon) {
        return Err("File di luar folder outputs tidak bisa diputar dari sini.".into());
    }
    let bytes = std::fs::read(&p).map_err(|e| format!("Gagal membaca audio: {e}"))?;
    Ok(STANDARD.encode(bytes))
}

#[tauri::command]
fn open_outputs_folder(path: Option<String>) -> Result<(), String> {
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

fn voices_dir() -> PathBuf {
    base_dir().join("voices")
}

/// If the data dir has a loose ref.wav but no voice library yet, adopt it
/// as the default voice "Suara Utama". Existing libraries are untouched.
fn ensure_default_voice() {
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

fn slugify(name: &str) -> String {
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
struct VoiceItem {
    slug: String,
    name: String,
    ref_path: String,
    transcript: Option<String>,
    duration_s: Option<f64>,
    is_default: bool,
}

#[tauri::command]
fn list_voices() -> Vec<VoiceItem> {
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
                ref_path: ref_path.to_string_lossy().to_string(),
                slug,
            });
        }
    }
    items.sort_by(|a, b| b.is_default.cmp(&a.is_default).then(a.name.cmp(&b.name)));
    items
}

fn probe_duration(path: &std::path::Path) -> Option<f64> {
    let out = Command::new("/opt/homebrew/bin/ffprobe")
        .args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"])
        .arg(path)
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

#[tauri::command]
fn pick_audio_file() -> Result<Option<String>, String> {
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

#[tauri::command]
fn add_voice(
    name: String,
    transcript: Option<String>,
    source_path: String,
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
    let status = Command::new("/opt/homebrew/bin/ffmpeg")
        .args(["-y", "-v", "error", "-i"])
        .arg(&src)
        .args(["-af", "loudnorm=I=-16:TP=-1.5:LRA=11", "-ar", "16000", "-ac", "1"])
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
    });
    std::fs::write(dir.join("meta.json"), meta.to_string())
        .map_err(|e| format!("Gagal menyimpan data suara: {e}"))?;
    Ok(serde_json::json!({
        "slug": slug, "name": name, "duration_s": duration, "warning": warning,
        "ref_path": dst.to_string_lossy(),
    }))
}

#[tauri::command]
fn delete_voice(slug: String) -> Result<(), String> {
    let meta: serde_json::Value = std::fs::read_to_string(
        voices_dir().join(&slug).join("meta.json"))
        .ok().and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    if meta.get("default").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Err("Suara utama tidak bisa dihapus.".into());
    }
    if slug.is_empty() || !slug.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("Nama suara tidak valid.".into());
    }
    let dir = voices_dir().join(&slug);
    if !dir.exists() {
        return Err("Suara tidak ditemukan.".into());
    }
    std::fs::remove_dir_all(&dir).map_err(|e| format!("Gagal menghapus suara: {e}"))
}


// ---------- Fitur v0.3.0: kamus, profil custom, antrean, export, musik,
// rekam suara, transkrip, notifikasi, API lokal ----------

fn store_path(name: &str) -> Result<PathBuf, String> {
    match name {
        "dictionary" | "profiles" | "queue" | "settings" => {
            Ok(base_dir().join(format!("{name}.json")))
        }
        _ => Err("Nama data tidak dikenal.".into()),
    }
}

fn load_store(name: &str) -> serde_json::Value {
    store_path(name).ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| serde_json::json!(null))
}

fn save_store(name: &str, data: &serde_json::Value) -> Result<(), String> {
    let path = store_path(name)?;
    std::fs::create_dir_all(base_dir()).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(data).unwrap_or_default())
        .map_err(|e| format!("Gagal menyimpan {name}: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("Gagal menyimpan {name}: {e}"))
}

#[tauri::command]
fn store_get(name: String) -> serde_json::Value {
    load_store(&name)
}

#[tauri::command]
fn store_save(name: String, data: serde_json::Value) -> Result<(), String> {
    save_store(&name, &data)
}

#[tauri::command]
fn notify(title: String, msg: String) {
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!(
        "display notification \"{}\" with title \"{}\"",
        esc(&msg), esc(&title));
    let _ = Command::new("osascript").args(["-e", &script]).status();
}

fn ffmpeg_bin() -> &'static str {
    "/opt/homebrew/bin/ffmpeg"
}

fn ensure_in_outputs(path: &str) -> Result<PathBuf, String> {
    let root = outputs_dir().canonicalize()
        .map_err(|_| "Folder outputs belum ada.".to_string())?;
    let p = PathBuf::from(path).canonicalize()
        .map_err(|_| "File tidak ditemukan.".to_string())?;
    if !p.starts_with(&root) {
        return Err("File di luar folder outputs.".into());
    }
    Ok(p)
}

#[tauri::command]
fn pick_file(kind: String) -> Result<Option<String>, String> {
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
fn read_text_file(path: String) -> Result<String, String> {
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

/// Export audio: format "mp3" atau "wav", loudnorm = target -16 LUFS.
#[tauri::command]
fn export_audio(path: String, format: String, loudnorm: bool) -> Result<serde_json::Value, String> {
    let src = ensure_in_outputs(&path)?;
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("audio").to_string();
    let suffix = if loudnorm { "-16lufs" } else { "-export" };
    let ext = if format == "mp3" { "mp3" } else { "wav" };
    let dst = src.with_file_name(format!("{stem}{suffix}.{ext}"));
    let mut cmd = Command::new(ffmpeg_bin());
    cmd.args(["-y", "-v", "error", "-i"]).arg(&src);
    if loudnorm {
        cmd.args(["-af", "loudnorm=I=-16:TP=-1.5:LRA=11"]);
    }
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
fn mix_music(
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

/// Generate ulang satu scene, ganti scene-XX.wav (backup .prev.wav),
/// bangun ulang full.wav + naskah.srt.
#[tauri::command]
async fn regenerate_scene(
    app: AppHandle,
    state: State<'_, AppState>,
    out_dir: String,
    scene_index: usize,
    segment: serde_json::Value,
    mode: String,
    engine: Option<String>,
    scene_texts: Vec<String>,
) -> Result<serde_json::Value, String> {
    let dir = ensure_in_outputs(&out_dir)?;
    if !dir.is_dir() {
        return Err("Folder naskah tidak ditemukan.".into());
    }
    let fname = format!("scene-{:02}.wav", scene_index + 1);
    let scene_path = dir.join(&fname);
    if !scene_path.exists() {
        return Err(format!("{fname} tidak ditemukan di folder naskah."));
    }
    let tmp = dir.join(format!(".regen-{fname}"));
    let text = segment.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let control = segment.get("control").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let ref_path = segment.get("ref").and_then(|v| v.as_str()).map(|s| s.to_string());
    let prompt_text = segment.get("prompt_text").and_then(|v| v.as_str()).map(|s| s.to_string());
    generate_to_file(&app, &state, text, mode.clone(), control, ref_path, prompt_text,
        engine, tmp.clone()).await?;
    // backup versi lama (satu level), lalu ganti
    let prev = dir.join(format!("scene-{:02}.prev.wav", scene_index + 1));
    let _ = std::fs::remove_file(&prev);
    std::fs::rename(&scene_path, &prev)
        .map_err(|e| format!("Gagal membackup scene lama: {e}"))?;
    std::fs::rename(&tmp, &scene_path)
        .map_err(|e| format!("Gagal mengganti scene: {e}"))?;
    // bangun ulang full.wav + SRT dari semua scene
    let mut scene_files: Vec<PathBuf> = Vec::new();
    for i in 1..=99 {
        let p = dir.join(format!("scene-{i:02}.wav"));
        if p.exists() { scene_files.push(p); } else { break; }
    }
    let mut parts: Vec<i16> = Vec::new();
    let mut sr_out = 48000u32;
    let mut infos = Vec::new();
    let mut cues = Vec::new();
    let mut offset = 0.0f64;
    for (idx, p) in scene_files.iter().enumerate() {
        let (samples, sr) = read_wav_pcm(p)?;
        sr_out = sr;
        let dur = samples.len() as f64 / sr as f64;
        infos.push(serde_json::json!({
            "file": p.file_name().unwrap().to_string_lossy(),
            "duration_s": (dur * 100.0).round() / 100.0,
        }));
        let cue_text = scene_texts.get(idx).cloned()
            .unwrap_or_else(|| format!("Scene {}", idx + 1));
        cues.push((offset, offset + dur, cue_text));
        offset += dur + 0.35;
        if idx > 0 {
            parts.extend(std::iter::repeat(0i16).take((sr as f64 * 0.35) as usize));
        }
        parts.extend(samples);
    }
    let full = dir.join("full.wav");
    write_wav_pcm(&full, &parts, sr_out)?;
    let mut srt = String::new();
    for (i, (a, b, text)) in cues.iter().enumerate() {
        srt.push_str(&format!("{}\n{} --> {}\n{}\n\n", i + 1, srt_time(*a), srt_time(*b), text));
    }
    std::fs::write(dir.join("naskah.srt"), srt)
        .map_err(|e| format!("Gagal menyimpan SRT: {e}"))?;
    let v = serde_json::json!({
        "type": "done", "out": full.to_string_lossy(),
        "out_dir": dir.to_string_lossy(), "scenes": infos,
        "duration_s": (parts.len() as f64 / sr_out as f64 * 100.0).round() / 100.0,
        "regenerated": scene_index + 1,
    });
    emit_event(&app, v.clone());
    Ok(v)
}

// ---------- Rekam suara (ffmpeg avfoundation) ----------

#[tauri::command]
fn start_recording(state: State<AppState>) -> Result<String, String> {
    let mut guard = state.recording.lock().unwrap();
    if guard.is_some() {
        return Err("Rekaman sudah berjalan.".into());
    }
    let dir = base_dir().join("recordings");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let out = dir.join(format!("rekaman-{stamp}.wav"));
    // Mikrofon bawaan MacBook; fallback device audio pertama.
    let mut last_err = String::new();
    for device in [":MacBook Pro Microphone", ":0"] {
        match Command::new(ffmpeg_bin())
            .args(["-y", "-v", "error", "-f", "avfoundation", "-i", device,
                   "-ar", "48000", "-ac", "1"])
            .arg(&out)
            .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped())
            .spawn()
        {
            Ok(child) => {
                *guard = Some((child, out.clone()));
                return Ok(out.to_string_lossy().to_string());
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    Err(format!("Gagal mulai rekam: {last_err}. Pastikan izin Mikrofon untuk NaraSuara aktif di Pengaturan macOS > Privasi & Keamanan > Mikrofon."))
}

#[tauri::command]
fn stop_recording(state: State<AppState>) -> Result<serde_json::Value, String> {
    let taken = state.recording.lock().unwrap().take();
    let (mut child, out) = taken.ok_or("Tidak ada rekaman yang berjalan.")?;
    // ffmpeg berhenti rapi dengan 'q' di stdin
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(b"q");
        let _ = stdin.flush();
    }
    let _ = child.wait();
    if !out.exists() {
        return Err("Rekaman gagal tersimpan. Cek izin Mikrofon di Pengaturan macOS.".into());
    }
    let dur = probe_duration(&out).unwrap_or(0.0);
    // Deteksi rekaman bisu (izin mikrofon belum diberikan biasanya -91 dB).
    if let Ok(vol) = Command::new(ffmpeg_bin())
        .args(["-i"]).arg(&out)
        .args(["-af", "volumedetect", "-f", "null", "-"])
        .output()
    {
        let err = String::from_utf8_lossy(&vol.stderr);
        for line in err.lines() {
            if line.contains("mean_volume:") {
                if let Some(v) = line.split(':').last()
                    .and_then(|x| x.trim().trim_end_matches(" dB").parse::<f64>().ok())
                {
                    if v < -60.0 {
                        return Err("Rekaman bisu — mikrofon tidak menangkap suara. Aktifkan izin Mikrofon untuk NaraSuara di Pengaturan macOS > Privasi & Keamanan > Mikrofon, lalu rekam lagi.".into());
                    }
                }
            }
        }
    }
    if dur < 0.5 {
        return Err("Rekaman terlalu pendek / mikrofon tidak menangkap suara. Cek izin Mikrofon.".into());
    }
    Ok(serde_json::json!({
        "path": out.to_string_lossy(), "duration_s": (dur * 100.0).round() / 100.0,
    }))
}

/// Auto-transkrip sampel suara (mlx-whisper base, Bahasa Indonesia).
#[tauri::command]
async fn transcribe_audio(path: String) -> Result<serde_json::Value, String> {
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

// ---------- API lokal (Tayang Studio / otomasi) ----------

fn api_settings() -> serde_json::Value {
    let mut s = load_store("settings");
    if !s.is_object() {
        s = serde_json::json!({});
    }
    if s.get("api_token").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
        let mut buf = [0u8; 16];
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            use std::io::Read;
            let _ = f.read_exact(&mut buf);
        }
        let token: String = buf.iter().map(|b| format!("{b:02x}")).collect();
        s["api_token"] = serde_json::json!(token);
        let _ = save_store("settings", &s);
    }
    if s.get("api_port").and_then(|v| v.as_u64()).is_none() {
        s["api_port"] = serde_json::json!(8790);
    }
    s
}

#[tauri::command]
fn api_status(state: State<AppState>) -> serde_json::Value {
    let s = api_settings();
    serde_json::json!({
        "running": state.api_running.load(std::sync::atomic::Ordering::SeqCst),
        "enabled": s.get("api_enabled").and_then(|v| v.as_bool()).unwrap_or(false),
        "port": s.get("api_port").and_then(|v| v.as_u64()).unwrap_or(8790),
        "token": s.get("api_token").and_then(|v| v.as_str()).unwrap_or(""),
    })
}

#[tauri::command]
fn api_set_enabled(
    app: AppHandle,
    state: State<AppState>,
    enabled: bool,
    port: Option<u64>,
) -> Result<serde_json::Value, String> {
    let mut s = api_settings();
    s["api_enabled"] = serde_json::json!(enabled);
    if let Some(p) = port {
        if !(1024..=65535).contains(&p) {
            return Err("Port harus antara 1024 dan 65535.".into());
        }
        s["api_port"] = serde_json::json!(p);
    }
    save_store("settings", &s)?;
    if enabled {
        start_api_server(&app)?;
    } else {
        state.api_running.store(false, std::sync::atomic::Ordering::SeqCst);
    }
    Ok(api_status(state))
}

fn start_api_server(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    if state.api_running.load(std::sync::atomic::Ordering::SeqCst) {
        return Ok(());
    }
    let s = api_settings();
    let port = s.get("api_port").and_then(|v| v.as_u64()).unwrap_or(8790) as u16;
    let listener = std::net::TcpListener::bind(("127.0.0.1", port))
        .map_err(|e| format!("Gagal membuka API di 127.0.0.1:{port}: {e}"))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    state.api_running.store(true, std::sync::atomic::Ordering::SeqCst);
    let app2 = app.clone();
    std::thread::spawn(move || {
        loop {
            let st = app2.state::<AppState>();
            if !st.api_running.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            match listener.accept() {
                Ok((stream, _)) => {
                    let app3 = app2.clone();
                    std::thread::spawn(move || handle_api_conn(&app3, stream));
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(200));
                }
                Err(_) => break,
            }
        }
        let st = app2.state::<AppState>();
        st.api_running.store(false, std::sync::atomic::Ordering::SeqCst);
    });
    Ok(())
}

fn api_respond(stream: &mut std::net::TcpStream, code: u32, body: &serde_json::Value) {
    let text = body.to_string();
    let status = match code {
        200 => "200 OK", 400 => "400 Bad Request", 401 => "401 Unauthorized",
        404 => "404 Not Found", _ => "500 Internal Server Error",
    };
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
        text.len());
    let _ = stream.write_all(resp.as_bytes());
}

fn handle_api_conn(app: &AppHandle, mut stream: std::net::TcpStream) {
    use std::io::Read;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut raw: Vec<u8> = Vec::new();
    let mut buf = [0u8; 8192];
    // baca header dulu
    let header_end = loop {
        match stream.read(&mut buf) {
            Ok(0) => return,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos + 4;
                }
                if raw.len() > 65536 { return; }
            }
            Err(_) => return,
        }
    };
    let header = String::from_utf8_lossy(&raw[..header_end]).to_string();
    let mut lines = header.lines();
    let request_line = lines.next().unwrap_or("").to_string();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("/").split('?').next().unwrap_or("/").to_string();
    let mut content_length = 0usize;
    let mut auth = String::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            match k.trim().to_lowercase().as_str() {
                "content-length" => content_length = v.trim().parse().unwrap_or(0),
                "authorization" => auth = v.trim().to_string(),
                _ => {}
            }
        }
    }
    let mut body_bytes = raw[header_end..].to_vec();
    while body_bytes.len() < content_length && body_bytes.len() < 5_000_000 {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => body_bytes.extend_from_slice(&buf[..n]),
            Err(_) => break,
        }
    }
    let body: serde_json::Value = serde_json::from_slice(&body_bytes)
        .unwrap_or_else(|_| serde_json::json!({}));

    if method == "GET" && path == "/health" {
        api_respond(&mut stream, 200, &serde_json::json!({
            "ok": true, "app": "NaraSuara", "version": "0.3.0",
        }));
        return;
    }
    let token = api_settings().get("api_token")
        .and_then(|v| v.as_str()).unwrap_or("").to_string();
    if token.is_empty() || auth != format!("Bearer {token}") {
        api_respond(&mut stream, 401, &serde_json::json!({
            "error": "Token tidak valid. Pakai header Authorization: Bearer <token dari Pengaturan NaraSuara>.",
        }));
        return;
    }
    let state = app.state::<AppState>();
    let result: Result<serde_json::Value, String> = match (method.as_str(), path.as_str()) {
        ("GET", "/voices") => Ok(serde_json::json!({
            "voices": list_voices().iter().map(|v| serde_json::json!({
                "slug": v.slug, "name": v.name, "duration_s": v.duration_s,
                "is_default": v.is_default,
            })).collect::<Vec<_>>(),
        })),
        ("POST", "/generate") => {
            let text = body.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let mode = body.get("mode").and_then(|v| v.as_str()).unwrap_or("clone").to_string();
            let control = body.get("control").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let engine = body.get("engine").and_then(|v| v.as_str()).unwrap_or("ane").to_string();
            let voice_slug = body.get("voice").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let voice = list_voices().into_iter()
                .find(|v| v.slug == voice_slug || (voice_slug.is_empty() && v.is_default));
            let (ref_path, prompt_text) = match &voice {
                Some(v) => (Some(v.ref_path.clone()),
                            if mode == "ultimate" { v.transcript.clone() } else { None }),
                None => (None, None),
            };
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
            let out = outputs_dir().join(format!("api-{stamp}.wav"));
            let _ = std::fs::create_dir_all(outputs_dir());
            tauri::async_runtime::block_on(generate_to_file(
                app, &state, text, mode.clone(), control,
                if mode == "design" { None } else { ref_path },
                prompt_text, Some(engine), out))
        }
        ("POST", "/naskah") => {
            let mode = body.get("mode").and_then(|v| v.as_str()).unwrap_or("clone").to_string();
            let engine = body.get("engine").and_then(|v| v.as_str()).unwrap_or("ane").to_string();
            let voices = list_voices();
            let mut segments = body.get("scenes").cloned().unwrap_or_else(|| serde_json::json!([]));
            if let Some(arr) = segments.as_array_mut() {
                for seg in arr.iter_mut() {
                    let slug = seg.get("voice").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    if seg.get("ref").is_none() {
                        if let Some(v) = voices.iter()
                            .find(|v| v.slug == slug || (slug.is_empty() && v.is_default)) {
                            seg["ref"] = serde_json::json!(v.ref_path);
                            if mode == "ultimate" && seg.get("prompt_text").is_none() {
                                if let Some(t) = &v.transcript {
                                    seg["prompt_text"] = serde_json::json!(t);
                                }
                            }
                        }
                    }
                }
            }
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
            let out_dir = outputs_dir().join(format!("naskah-api-{stamp}"));
            tauri::async_runtime::block_on(segments_to_dir(
                app, &state, segments, mode, Some(engine), out_dir))
        }
        ("POST", "/regenerate") => {
            let out_dir = body.get("out_dir").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let scene_index = body.get("scene_index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let mode = body.get("mode").and_then(|v| v.as_str()).unwrap_or("clone").to_string();
            let engine = body.get("engine").and_then(|v| v.as_str()).unwrap_or("ane").to_string();
            let scene_texts: Vec<String> = body.get("scene_texts")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            let mut segment = body.get("segment").cloned().unwrap_or_else(|| serde_json::json!({}));
            if segment.get("ref").is_none() {
                let slug = segment.get("voice").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if let Some(v) = list_voices().into_iter()
                    .find(|v| v.slug == slug || (slug.is_empty() && v.is_default)) {
                    segment["ref"] = serde_json::json!(v.ref_path);
                    if mode == "ultimate" && segment.get("prompt_text").is_none() {
                        if let Some(t) = &v.transcript {
                            segment["prompt_text"] = serde_json::json!(t);
                        }
                    }
                }
            }
            // regenerate_scene adalah tauri command; panggil logika yang sama
            // lewat block_on dengan State dari app handle.
            tauri::async_runtime::block_on(regenerate_scene(
                app.clone(), app.state::<AppState>(), out_dir, scene_index,
                segment, mode, Some(engine), scene_texts))
        }
        _ => {
            api_respond(&mut stream, 404, &serde_json::json!({
                "error": "Endpoint tidak dikenal. Tersedia: GET /health, GET /voices, POST /generate, POST /naskah, POST /regenerate.",
            }));
            return;
        }
    };
    match result {
        Ok(v) => api_respond(&mut stream, 200, &v),
        Err(e) => api_respond(&mut stream, 400, &serde_json::json!({ "error": e })),
    }
}

fn main() {
    tauri::Builder::default()
        .manage(AppState::default())
        .setup(|app| {
            if api_settings().get("api_enabled").and_then(|v| v.as_bool()).unwrap_or(false) {
                let _ = start_api_server(app.handle());
            }
            let secs = app.state::<AppState>().idle_unload_secs;
            if secs > 0 {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    let interval = Duration::from_secs((secs / 2).clamp(1, 30));
                    loop {
                        std::thread::sleep(interval);
                        let st = handle.state::<AppState>();
                        reap_idle_workers(&st);
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            generate,
            generate_segments,
            stop,
            worker_status,
            list_outputs,
            read_audio_base64,
            open_outputs_folder,
            list_voices,
            pick_audio_file,
            add_voice,
            delete_voice,
            store_get,
            store_save,
            notify,
            pick_file,
            read_text_file,
            export_audio,
            mix_music,
            regenerate_scene,
            start_recording,
            stop_recording,
            transcribe_audio,
            api_status,
            api_set_enabled
        ])
        .run(tauri::generate_context!())
        .expect("error saat menjalankan NaraSuara");
}

