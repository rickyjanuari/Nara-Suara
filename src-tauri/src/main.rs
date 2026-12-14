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
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("Tulis dulu teks yang mau dibacakan.".into());
    }
    std::fs::create_dir_all(outputs_dir())
        .map_err(|e| format!("Tidak bisa membuat folder outputs: {e}"))?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let out = outputs_dir().join(format!("suara-{stamp}.wav"));
    if engine.as_deref() == Some("fast") {
        begin_fast(&state)?;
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
        end_fast(&state);
        return result;
    }
    let req = serde_json::json!({
        "id": stamp, "text": text, "mode": mode, "control": control,
        "out": out.to_string_lossy(), "ref": ref_path, "prompt_text": prompt_text,
    });
    send_request(&app, &state, req, engine.as_deref() == Some("ane")).await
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
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| format!("Tidak bisa membuat folder naskah: {e}"))?;
    if engine.as_deref() == Some("fast") {
        begin_fast(&state)?;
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
        end_fast(&state);
        return result;
    }
    let req = serde_json::json!({
        "id": stamp, "type": "segments", "mode": mode,
        "segments": segments, "out_dir": out_dir.to_string_lossy(),
    });
    send_request(&app, &state, req, engine.as_deref() == Some("ane")).await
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
    if !p.starts_with(&dir) {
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


fn main() {
    tauri::Builder::default()
        .manage(AppState::default())
        .setup(|app| {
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
            delete_voice
        ])
        .run(tauri::generate_context!())
        .expect("error saat menjalankan NaraSuara");
}

