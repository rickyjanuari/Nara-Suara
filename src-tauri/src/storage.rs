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
        "dictionary" | "profiles" | "queue" | "settings" | "projects" => {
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

/// Provider AI Poles Teks yang diizinkan. agy/gemini/claude/codex adalah
/// layanan cloud (teks dikirim keluar Mac); ollama berjalan lokal.
pub const AI_PROVIDERS: [&str; 5] = ["agy", "gemini", "claude", "codex", "ollama"];

pub fn validate_ai_provider(provider: &str) -> Result<(), String> {
    if AI_PROVIDERS.contains(&provider) {
        Ok(())
    } else {
        Err(format!(
            "Provider AI '{provider}' tidak dikenal. Pilihan: {}.",
            AI_PROVIDERS.join(", ")
        ))
    }
}

pub fn validate_ai_model(model: &str) -> Result<(), String> {
    if model.trim().starts_with('-') {
        Err("Nama model tidak boleh diawali tanda '-'.".into())
    } else {
        Ok(())
    }
}

#[tauri::command]
pub fn store_save(name: String, data: serde_json::Value) -> Result<(), String> {
    // Validasi settings di pintu masuk agar backup JSON hasil import tidak
    // bisa menyelipkan provider/model berbahaya.
    if name == "settings" {
        if let Some(p) = data.get("ai_cli").and_then(|v| v.as_str()) {
            if !p.trim().is_empty() {
                validate_ai_provider(p.trim())?;
            }
        }
        if let Some(m) = data.get("ai_model").and_then(|v| v.as_str()) {
            validate_ai_model(m)?;
        }
    }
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
        "csv" => "Pilih file CSV batch (judul,teks,suara,gaya)",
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
    if !["txt", "md", "json", "csv"].contains(&ext.as_str()) {
        return Err(format!("Format .{ext} tidak didukung. Pakai .txt, .md, atau .json."));
    }
    let meta = std::fs::metadata(&p).map_err(|_| "File tidak ditemukan.".to_string())?;
    if meta.len() > 2_000_000 {
        return Err("File terlalu besar (maks 2 MB).".into());
    }
    std::fs::read_to_string(&p).map_err(|e| format!("Gagal membaca file: {e}"))
}

fn find_cli(name: &str) -> Option<PathBuf> {
    // Whitelist ketat: nama provider tidak pernah ditempel bebas ke path.
    if validate_ai_provider(name).is_err() {
        return None;
    }
    let home = std::env::var("HOME").unwrap_or_default();
    let candidates = [
        PathBuf::from(format!("{home}/.local/bin/{name}")),
        PathBuf::from(format!("/opt/homebrew/bin/{name}")),
        PathBuf::from(format!("/usr/local/bin/{name}")),
        PathBuf::from(format!("/usr/bin/{name}")),
    ];
    candidates.into_iter().find(|p| p.exists())
}

#[tauri::command]
pub fn list_ai_models(provider: String) -> Vec<String> {
    match provider.as_str() {
        "ollama" => {
            if let Some(bin) = find_cli("ollama") {
                if let Ok(out) = Command::new(bin).arg("list").output() {
                    if out.status.success() {
                        let s = String::from_utf8_lossy(&out.stdout);
                        let models: Vec<String> = s
                            .lines()
                            .skip(1)
                            .filter_map(|l| l.split_whitespace().next())
                            .map(|m| m.to_string())
                            .collect();
                        if !models.is_empty() {
                            return models;
                        }
                    }
                }
            }
            vec!["(belum ada model Ollama)".into()]
        }
        "agy" => {
            if let Some(bin) = find_cli("agy") {
                if let Ok(out) = Command::new(bin).arg("models").output() {
                    if out.status.success() {
                        let s = String::from_utf8_lossy(&out.stdout);
                        let models: Vec<String> = s
                            .lines()
                            .filter(|l| l.contains('\t'))
                            .filter_map(|l| l.split('\t').nth(1))
                            .map(|m| m.trim().to_string())
                            .filter(|m| !m.is_empty())
                            .collect();
                        if !models.is_empty() {
                            return models;
                        }
                    }
                }
            }
            vec!["Gemini 4 Neon (Low)".into(), "Gemini 4 Neon (Medium)".into()]
        }
        "gemini" => vec![
            "default".into(),
            "gemini-2.5-pro".into(),
            "gemini-2.5-flash".into(),
        ],
        "claude" => vec![
            "default".into(),
            "sonnet".into(),
            "opus".into(),
            "haiku".into(),
        ],
        "codex" => vec![
            "default".into(),
            "o4-mini".into(),
            "gpt-4.1".into(),
        ],
        _ => vec!["default".into()],
    }
}

#[tauri::command]
pub async fn polish_text_cli(
    text: String,
    lang: String,
    provider: Option<String>,
    model: Option<String>,
) -> Result<String, String> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("Teks kosong.".into());
    }
    let cfg = load_store("settings");
    let prov = provider
        .filter(|s| !s.trim().is_empty())
        .or_else(|| cfg.get("ai_cli").and_then(|v| v.as_str()).map(|s| s.to_string()))
        .unwrap_or_else(|| "agy".into());
    let ollama_model = model
        .filter(|s| !s.trim().is_empty())
        .or_else(|| cfg.get("ai_model").and_then(|v| v.as_str()).map(|s| s.to_string()))
        .unwrap_or_else(|| "llama3.2".into());
    validate_ai_provider(&prov)?;
    validate_ai_model(&ollama_model)?;

    let instruction = match lang.as_str() {
        "sunda" => "Ubah dan poles teks berikut menjadi Basa Sunda lisan yang sangat kental dan natural seperti orang Sunda Bandung berbicara sehari-hari agar dibaca TTS terdengar Sunda banget. ATURAN WAJIB: (1) Bedakan 3 bunyi vokal 'e': tulis 'eu' secara eksplisit (contoh: bener -> beuner, lemes -> leumeus, sebel -> seubeul, leutik, geulis, teuing, beuki, meureun, heueuh, jeung, keur, deui, leuwih, -keun), dan tulis 'é' taling dengan aksen (tétéh, bérés, kénéh, hésé, gedé, ogé, bédana). (2) Pakai akhiran khas Sunda '-keun' (bukan -ken), '-na', dan pertahankan 'h' akhir (imah, atuh, mah, téh, heueuh). (3) Pakai awalan lisan 'ng-'/'ny-' (ngobrol, nyaho, nyobian), jangan awalan Indonesia meng-/meny-. (4) Sisipkan partikel cengkok Sunda (mah, téh, atuh, da, geura, nya, euy bila pas) dengan tanda koma jeda napas agar intonasinya mengalir. (5) Konsisten undak-usuk basa (loma atau lemes, jangan dicampur dalam satu kalimat). (6) Tulis angka dalam Basa Sunda (hiji, dua, tilu, opat, lima, genep, tujuh, dalapan, salapan, sapuluh, saratus, sarébu, sajuta). Pertahankan makna aslinya. Kembalikan HANYA teks hasil polesan tanpa penjelasan atau tanda kutip.",
        "id" => "Poles teks berikut menjadi Bahasa Indonesia lisan yang natural, mengalir, dan enak dibacakan untuk narasi audio/video (kalimat tidak terlalu panjang, tanda koma jeda napas pas). Pertahankan makna aslinya. Kembalikan HANYA teks hasil polesan tanpa penjelasan atau tanda kutip.",
        "jawa" => "Ubah dan poles teks berikut menjadi Bahasa Jawa lisan yang natural seperti penutur asli berbicara sehari-hari, dengan jeda koma yang enak dibacakan TTS. Pertahankan makna aslinya. Kembalikan HANYA teks hasil polesan tanpa penjelasan atau tanda kutip.",
        "en" => "Rewrite and polish the following text into natural, conversational spoken English suitable for voiceover narration (clear rhythm, natural breathing pauses). Keep the original meaning. Return ONLY the polished text with no explanation or quotes.",
        "raw" => "",
        other => {
            // handled below
            let _ = other;
            ""
        }
    };
    let full_prompt = if lang == "raw" {
        text
    } else if instruction.is_empty() {
        format!(
            "Translate and polish the following text into natural spoken {lang} suitable for voiceover narration (natural rhythm and breathing pauses). Keep the original meaning. Return ONLY the polished text with no explanation or quotes.\n\n{text}"
        )
    } else {
        format!("{instruction}\n\n{text}")
    };

    let bin = find_cli(&prov).ok_or_else(|| {
        format!("CLI '{prov}' tidak ditemukan di Mac ini. Pilih CLI lain di Pengaturan → AI Poles Teks.")
    })?;

    let home = std::env::var("HOME").unwrap_or_default();
    let path_env = format!(
        "{home}/.local/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin"
    );

    let out = tauri::async_runtime::spawn_blocking(move || {
        let mut cmd = Command::new(&bin);
        cmd.env("PATH", &path_env)
            .stdin(std::process::Stdio::null());
        let use_model = !ollama_model.is_empty()
            && ollama_model != "default"
            && !ollama_model.starts_with('(');
        match prov.as_str() {
            "agy" => {
                let agy_model = if use_model { ollama_model.as_str() } else { "Gemini 4 Neon (Low)" };
                cmd.args(["--disable-slash-commands", "--model", agy_model, "-p", &full_prompt]);
            }
            "gemini" => {
                if use_model { cmd.args(["-m", &ollama_model]); }
                cmd.args(["-p", &full_prompt]);
            }
            "claude" => {
                if use_model { cmd.args(["--model", &ollama_model]); }
                cmd.args(["-p", &full_prompt]);
            }
            "codex" => {
                cmd.args(["exec", "--skip-git-repo-check"]);
                if use_model { cmd.args(["-m", &ollama_model]); }
                cmd.arg(&full_prompt);
            }
            "ollama" => {
                cmd.args(["run", &ollama_model, &full_prompt]);
            }
            _ => {
                cmd.args(["-p", &full_prompt]);
            }
        }
        cmd.output()
    })
    .await
    .map_err(|e| format!("Task gagal: {e}"))?
    .map_err(|e| format!("Gagal menjalankan CLI: {e}"))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let tail: String = err.lines().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" ");
        return Err(format!("AI CLI gagal: {tail}"));
    }
    let result = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if result.is_empty() {
        return Err("AI CLI mengembalikan teks kosong.".into());
    }
    Ok(result)
}

#[tauri::command]
pub async fn generate_dialog_cli(
    topic: String,
    speakers: Vec<String>,
    lines: Option<u32>,
    lang: String,
) -> Result<Vec<serde_json::Value>, String> {
    let topic = topic.trim().to_string();
    if topic.is_empty() {
        return Err("Tulis topik dialog dulu.".into());
    }
    let count = lines.unwrap_or(6).clamp(2, 16);
    let sp_list = if speakers.is_empty() {
        vec!["Speaker 1".to_string(), "Speaker 2".to_string()]
    } else {
        speakers
    };
    let sp_names = sp_list.join(", ");
    let lang_label = match lang.as_str() {
        "en" => "natural conversational English",
        "sunda" => "Basa Sunda lisan yang natural",
        _ => "Bahasa Indonesia lisan yang santai dan natural",
    };
    let prompt = format!(
        "Buatkan skrip dialog {count} baris dalam {lang_label} tentang topik: \"{topic}\". \
         Gunakan HANYA nama pembicara berikut secara bergantian: {sp_names}. \
         Format WAJIB tiap baris persis: NamaPembicara: teks ucapan \
         (tanpa nomor urut, tanpa tanda bintang/markdown, tanpa penjelasan pembuka/penutup). \
         Setiap baris 1-2 kalimat pendek yang enak dibacakan untuk voiceover."
    );
    let raw = polish_text_cli(prompt, "raw".into(), None, None).await?;
    let mut out = Vec::new();
    for line in raw.lines() {
        let l = line.trim().trim_start_matches(|c: char| c == '-' || c == '*' || c.is_ascii_digit() || c == '.').trim();
        if let Some((sp, txt)) = l.split_once(':') {
            let sp = sp.trim().trim_matches('*').trim();
            let txt = txt.trim().trim_matches('"').trim();
            if !sp.is_empty() && !txt.is_empty() {
                out.push(serde_json::json!({ "speaker": sp, "text": txt }));
            }
        }
    }
    if out.is_empty() {
        return Err("Format dialog dari AI tidak terbaca. Coba klik lagi.".into());
    }
    Ok(out)
}


#[cfg(test)]
mod tests {
    use super::{validate_ai_model, validate_ai_provider};

    #[test]
    fn provider_whitelist() {
        for ok in ["agy", "gemini", "claude", "codex", "ollama"] {
            assert!(validate_ai_provider(ok).is_ok(), "{ok}");
        }
        for bad in ["../evil", "/bin/sh", "curl", "", "AGY", "agy "] {
            assert!(validate_ai_provider(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn model_flag_injection_rejected() {
        assert!(validate_ai_model("gemini-2.5-pro").is_ok());
        assert!(validate_ai_model("default").is_ok());
        assert!(validate_ai_model("--dangerous").is_err());
        assert!(validate_ai_model("  -x").is_err());
    }
}
