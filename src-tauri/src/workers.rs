use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};
use crate::audio::{read_wav_pcm, split_chunks, srt_time, write_wav_pcm};
use crate::paths::{base_dir, ensure_in_outputs, fast_bin, outputs_dir};

pub struct Worker {
    child: Child,
    stdin: ChildStdin,
}

pub struct AppState {
    worker: Mutex<Option<Worker>>,
    ane_worker: Mutex<Option<Worker>>,
    mlx_worker: Mutex<Option<Worker>>,
    phonon_worker: Mutex<Option<Worker>>,
    pending: Mutex<Option<Sender<Result<serde_json::Value, String>>>>,
    fast_pid: Mutex<Option<u32>>,
    worker_last_activity: Mutex<Option<Instant>>,
    ane_last_activity: Mutex<Option<Instant>>,
    mlx_last_activity: Mutex<Option<Instant>>,
    phonon_last_activity: Mutex<Option<Instant>>,
    pub idle_unload_secs: u64,
    pub recording: Mutex<Option<(Child, PathBuf, Option<std::sync::mpsc::Receiver<String>>)>>,
    pub api_running: std::sync::atomic::AtomicBool,
}

/// SUARA_IDLE_UNLOAD_SECS: default 600 (10 minutes), 0 disables,
/// invalid values fall back to 600.
pub fn idle_unload_secs() -> u64 {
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
            mlx_worker: Mutex::new(None),
            phonon_worker: Mutex::new(None),
            pending: Mutex::new(None),
            fast_pid: Mutex::new(None),
            worker_last_activity: Mutex::new(None),
            ane_last_activity: Mutex::new(None),
            mlx_last_activity: Mutex::new(None),
            phonon_last_activity: Mutex::new(None),
            idle_unload_secs: idle_unload_secs(),
            recording: Mutex::new(None),
            api_running: std::sync::atomic::AtomicBool::new(false),
        }
    }
}

pub fn touch_activity(state: &AppState, kind: &str) {
    let slot = match kind {
        "ane" => &state.ane_last_activity,
        "mlx" => &state.mlx_last_activity,
        "phonon" => &state.phonon_last_activity,
        _ => &state.worker_last_activity,
    };
    *slot.lock().unwrap() = Some(Instant::now());
}

pub fn clear_activity(state: &AppState, kind: &str) {
    let slot = match kind {
        "ane" => &state.ane_last_activity,
        "mlx" => &state.mlx_last_activity,
        "phonon" => &state.phonon_last_activity,
        _ => &state.worker_last_activity,
    };
    *slot.lock().unwrap() = None;
}

/// Kill persistent workers idle for >= idle_unload_secs. Never runs while a
/// generation is pending; re-checks pending + elapsed after taking the slot
/// lock so a just-started request can never be killed.
pub fn reap_idle_workers(state: &AppState) {
    let secs = state.idle_unload_secs;
    if secs == 0 || state.pending.lock().unwrap().is_some() {
        return;
    }
    let limit = Duration::from_secs(secs);
    for (kind, slot, last) in [
        ("pytorch", &state.worker, &state.worker_last_activity),
        ("ane", &state.ane_worker, &state.ane_last_activity),
        ("mlx", &state.mlx_worker, &state.mlx_last_activity),
        ("phonon", &state.phonon_worker, &state.phonon_last_activity),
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
        clear_activity(state, kind);
    }
}

#[tauri::command]
pub fn worker_status(state: State<AppState>) -> serde_json::Value {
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
        "mlx": info(&state.mlx_worker, &state.mlx_last_activity),
        "phonon": info(&state.phonon_worker, &state.phonon_last_activity),
        "pytorch": info(&state.worker, &state.worker_last_activity),
    })
}

pub fn finish_pending(state: &AppState, result: Result<serde_json::Value, String>) {
    if let Some(tx) = state.pending.lock().unwrap().take() {
        let _ = tx.send(result);
    }
}

pub fn ensure_worker(app: &AppHandle, state: &State<AppState>, kind: &str) -> Result<(), String> {
    let mut guard = match kind {
        "ane" => state.ane_worker.lock().unwrap(),
        "mlx" => state.mlx_worker.lock().unwrap(),
        "phonon" => state.phonon_worker.lock().unwrap(),
        _ => state.worker.lock().unwrap(),
    };
    if let Some(w) = guard.as_mut() {
        match w.child.try_wait() {
            Ok(None) => return Ok(()),
            _ => *guard = None, // worker died; respawn below
        }
    }
    let base = base_dir();
    let (python, script, log_name, label) = match kind {
        "ane" => (base.join("ane-env/bin/python"), base.join("ane_worker.py"), "ane-worker.log", "ANE"),
        "mlx" => (base.join("ane-env/bin/python"), base.join("mlx_worker.py"), "mlx-worker.log", "MLX"),
        "phonon" => (base.join("ane-env/bin/python"), base.join("phonon_worker.py"), "phonon-worker.log", "Phonon"),
        _ => (base.join(".venv/bin/python"), base.join("worker.py"), "worker.log", "PyTorch"),
    };
    if !python.exists() || !script.exists() {
        return Err(format!(
            "Engine {label} tidak ditemukan di {}. Pakai engine lain, atau pastikan folder voxcpm-ricky masih ada.",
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
    let kind_owned = kind.to_string();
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
                    touch_activity(&st, &kind_owned);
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
        match kind_owned.as_str() {
            "ane" => *st.ane_worker.lock().unwrap() = None,
            "mlx" => *st.mlx_worker.lock().unwrap() = None,
            "phonon" => *st.phonon_worker.lock().unwrap() = None,
            _ => *st.worker.lock().unwrap() = None,
        }
        clear_activity(&st, &kind_owned);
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
    touch_activity(state, kind);
    Ok(())
}

pub async fn send_request(
    app: &AppHandle,
    state: &State<'_, AppState>,
    mut req: serde_json::Value,
    kind: &str,
) -> Result<serde_json::Value, String> {
    if let Some(obj) = req.as_object_mut() {
        let cfg = crate::storage::load_store("settings");
        if !obj.contains_key("cfg_value") {
            let v = cfg.get("cfg_value").and_then(|v| v.as_f64()).unwrap_or(1.7).clamp(1.0, 4.0);
            obj.insert("cfg_value".into(), serde_json::json!(v));
        }
        if !obj.contains_key("steps") {
            let v = cfg.get("steps").and_then(|v| v.as_u64()).unwrap_or(20).clamp(5, 30);
            obj.insert("steps".into(), serde_json::json!(v));
        }
        if !obj.contains_key("pause_s") {
            let v = cfg.get("pause_s").and_then(|v| v.as_f64()).unwrap_or(0.30).clamp(0.0, 1.5);
            obj.insert("pause_s".into(), serde_json::json!(v));
        }
        if kind == "mlx" && !obj.contains_key("mlx_model") {
            if let Some(m) = cfg.get("mlx_model").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
                obj.insert("mlx_model".into(), serde_json::json!(m));
            }
        }
        if kind == "phonon" && !obj.contains_key("phonon_voice") {
            if let Some(v) = cfg.get("phonon_voice").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
                obj.insert("phonon_voice".into(), serde_json::json!(v));
            }
        }
        if kind == "pytorch" {
            if !obj.contains_key("lora_enabled") {
                let en = cfg.get("lora_enabled").and_then(|v| v.as_bool()).unwrap_or(true);
                obj.insert("lora_enabled".into(), serde_json::json!(en));
            }
            if !obj.contains_key("lora_name") {
                if let Some(n) = cfg.get("lora_name").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
                    obj.insert("lora_name".into(), serde_json::json!(n));
                }
            }
        }
    }
    if state.pending.lock().unwrap().is_some() {
        return Err("Masih ada proses generate yang berjalan.".into());
    }
    touch_activity(state, kind);
    let (tx, rx) = channel::<Result<serde_json::Value, String>>();
    *state.pending.lock().unwrap() = Some(tx);
    if let Err(e) = ensure_worker(app, state, kind) {
        *state.pending.lock().unwrap() = None;
        return Err(e);
    }
    {
        let mut guard = match kind {
            "ane" => state.ane_worker.lock().unwrap(),
            "mlx" => state.mlx_worker.lock().unwrap(),
            "phonon" => state.phonon_worker.lock().unwrap(),
            _ => state.worker.lock().unwrap(),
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
    touch_activity(state, kind);
    result
}


// ---------- Engine Cepat (voxcpm-rs, Rust/Metal) ----------

pub fn emit_event(app: &AppHandle, v: serde_json::Value) {
    let _ = app.emit("worker-event", &v);
}

#[allow(clippy::too_many_arguments)]
pub fn gen_fast_audio(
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
    // Acting tags: [jeda 0,5] = hening persis, [bisik]/[tekanan]/dll =
    // gaya untuk potongan berikutnya. Tanpa tag = perilaku lama.
    if crate::features::has_acting_tags(text) {
        let mut parts: Vec<i16> = Vec::new();
        let mut sr_out = 48000u32;
        for part in crate::features::parse_acting_tags(text) {
            match part {
                crate::features::ActingPart::Pause(secs) => {
                    parts.extend(std::iter::repeat(0i16)
                        .take((sr_out as f64 * secs) as usize));
                }
                crate::features::ActingPart::Speech { text: t, style } => {
                    let ctl = match &style {
                        Some(s) if !control.is_empty() =>
                            format!("{control}, {s}"),
                        Some(s) => s.clone(),
                        None => control.to_string(),
                    };
                    let (samples, sr) = gen_fast_audio(
                        app, state, &t, mode, &ctl, Some(ref_path), prompt_text,
                        seed_base, scene)?;
                    sr_out = sr;
                    parts.extend(samples);
                }
            }
        }
        return Ok((parts, sr_out));
    }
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


pub fn begin_fast(state: &AppState) -> Result<(), String> {
    if state.pending.lock().unwrap().is_some() || state.fast_pid.lock().unwrap().is_some() {
        return Err("Masih ada proses generate yang berjalan.".into());
    }
    let (tx, _rx) = channel::<Result<serde_json::Value, String>>();
    *state.pending.lock().unwrap() = Some(tx);
    Ok(())
}

pub fn end_fast(state: &AppState) {
    *state.pending.lock().unwrap() = None;
    *state.fast_pid.lock().unwrap() = None;
}

pub async fn generate_to_file(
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
        let prov_text = text.clone();
        let prov_slug = crate::features::voice_slug_from_ref(ref_path.as_deref());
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
        if result.is_ok() {
            crate::features::write_provenance(&out, "fast",
                &prov_slug, &prov_text, "single");
        }
        return result;
    }
    let slug = crate::features::voice_slug_from_ref(ref_path.as_deref());
    let req = serde_json::json!({
        "id": stamp, "text": text.clone(), "mode": mode, "control": control,
        "out": out.to_string_lossy(), "ref": ref_path, "prompt_text": prompt_text,
    });
    let eng = engine.clone().unwrap_or_else(|| "pytorch".into());
    let result = send_request(app, state, req, &eng).await;
    if result.is_ok() {
        crate::features::write_provenance(&out, &eng, &slug, &text, "single");
    }
    result
}

#[tauri::command]
pub async fn generate(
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

pub async fn segments_to_dir(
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
    let prov_text = segments.as_array().map(|a| a.iter()
        .filter_map(|s| s.get("text").and_then(|t| t.as_str()))
        .collect::<Vec<_>>().join("\n")).unwrap_or_default();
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
        if result.is_ok() {
            crate::features::write_provenance(&out_dir, "fast", "multi", &prov_text, "naskah");
        }
        return result;
    }
    let eng = engine.clone().unwrap_or_else(|| "pytorch".into());
    let req = serde_json::json!({
        "id": stamp, "type": "segments", "mode": mode,
        "segments": segments, "out_dir": out_dir.to_string_lossy(),
    });
    let result = send_request(app, state, req, &eng).await;
    if result.is_ok() {
        crate::features::write_provenance(&out_dir, &eng, "multi", &prov_text, "naskah");
    }
    result
}


#[tauri::command]
pub async fn generate_segments(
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
pub fn unload_workers(state: State<AppState>) -> Result<bool, String> {
    if state.pending.lock().unwrap().is_some() {
        return Err("Tidak bisa membebaskan RAM saat sedang generate.".into());
    }
    let mut unloaded = false;
    for (kind, slot) in [
        ("pytorch", &state.worker),
        ("ane", &state.ane_worker),
        ("mlx", &state.mlx_worker),
        ("phonon", &state.phonon_worker),
    ] {
        let mut guard = slot.lock().unwrap();
        if let Some(mut w) = guard.take() {
            let _ = w.child.kill();
            let _ = w.child.wait();
            clear_activity(&state, kind);
            unloaded = true;
        }
    }
    Ok(unloaded)
}

#[tauri::command]
pub fn stop(state: State<AppState>) -> Result<(), String> {
    if let Some(pid) = state.fast_pid.lock().unwrap().take() {
        let _ = Command::new("/bin/kill").arg(pid.to_string()).status();
    }
    let mut signalled = false;
    for slot in [&state.worker, &state.ane_worker, &state.mlx_worker, &state.phonon_worker] {
        let guard = slot.lock().unwrap();
        if let Some(w) = guard.as_ref() {
            let _ = Command::new("/bin/kill")
                .args(["-USR1", &w.child.id().to_string()])
                .status();
            signalled = true;
        }
    }
    if !signalled {
        finish_pending(&state, Err("Generate dihentikan.".into()));
    }
    Ok(())
}


#[tauri::command]
pub async fn regenerate_scene(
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
        let cue_text = scene_texts.get(idx)
            .map(|t| crate::features::strip_acting_tags(t))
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


