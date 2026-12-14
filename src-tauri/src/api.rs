use std::io::Write;
use std::time::Duration;
use tauri::{AppHandle, Manager, State};
use crate::paths::outputs_dir;
use crate::storage::{load_store, save_store};
use crate::voices::list_voices;
use crate::workers::{generate_to_file, regenerate_scene, segments_to_dir, AppState};

pub fn api_settings() -> serde_json::Value {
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
pub fn api_status(state: State<AppState>) -> serde_json::Value {
    let s = api_settings();
    serde_json::json!({
        "running": state.api_running.load(std::sync::atomic::Ordering::SeqCst),
        "enabled": s.get("api_enabled").and_then(|v| v.as_bool()).unwrap_or(false),
        "port": s.get("api_port").and_then(|v| v.as_u64()).unwrap_or(8790),
        "token": s.get("api_token").and_then(|v| v.as_str()).unwrap_or(""),
    })
}

#[tauri::command]
pub fn api_set_enabled(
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

pub fn start_api_server(app: &AppHandle) -> Result<(), String> {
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

pub fn api_respond(stream: &mut std::net::TcpStream, code: u32, body: &serde_json::Value) {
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

pub fn handle_api_conn(app: &AppHandle, mut stream: std::net::TcpStream) {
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
            "ok": true, "app": "NaraSuara", "version": env!("CARGO_PKG_VERSION"),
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
                    // Abaikan ref/prompt_text dari pemanggil: selalu resolve
                    // dari pustaka suara agar API tidak bisa membaca file
                    // audio sembarang di disk.
                    if let Some(obj) = seg.as_object_mut() {
                        obj.remove("ref");
                        obj.remove("prompt_text");
                    }
                    let slug = seg.get("voice").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    if let Some(v) = voices.iter()
                        .find(|v| v.slug == slug || (slug.is_empty() && v.is_default)) {
                        seg["ref"] = serde_json::json!(v.ref_path);
                        if mode == "ultimate" {
                            if let Some(t) = &v.transcript {
                                seg["prompt_text"] = serde_json::json!(t);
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
            // Sama seperti /naskah: ref/prompt_text pemanggil diabaikan.
            if let Some(obj) = segment.as_object_mut() {
                obj.remove("ref");
                obj.remove("prompt_text");
            }
            let slug = segment.get("voice").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if let Some(v) = list_voices().into_iter()
                .find(|v| v.slug == slug || (slug.is_empty() && v.is_default)) {
                segment["ref"] = serde_json::json!(v.ref_path);
                if mode == "ultimate" {
                    if let Some(t) = &v.transcript {
                        segment["prompt_text"] = serde_json::json!(t);
                    }
                }
            }
            // regenerate_scene adalah tauri command; panggil logika yang sama
            // lewat block_on dengan State dari app handle.
            tauri::async_runtime::block_on(regenerate_scene(
                app.clone(), app.state::<AppState>(), out_dir, scene_index,
                segment, mode, Some(engine), scene_texts))
        }
        ("POST", "/karaoke") => {
            let path = body.get("path").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let wpl = body.get("words_per_line").and_then(|v| v.as_u64())
                .map(|n| n as usize);
            tauri::async_runtime::block_on(
                crate::features::karaoke_export(path, wpl))
        }
        ("POST", "/timeline") => {
            let dir = body.get("dir").and_then(|v| v.as_str()).unwrap_or("").to_string();
            crate::features::timeline_export(dir)
        }
        _ => {
            api_respond(&mut stream, 404, &serde_json::json!({
                "error": "Endpoint tidak dikenal. Tersedia: GET /health, GET /voices, POST /generate, POST /naskah, POST /regenerate, POST /karaoke, POST /timeline.",
            }));
            return;
        }
    };
    match result {
        Ok(v) => api_respond(&mut stream, 200, &v),
        Err(e) => api_respond(&mut stream, 400, &serde_json::json!({ "error": e })),
    }
}


