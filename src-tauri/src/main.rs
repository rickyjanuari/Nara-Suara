#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod features;
mod audio;
mod paths;
mod storage;
mod voices;
mod workers;

use std::time::Duration;
use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .manage(workers::AppState::default())
        .setup(|app| {
            if api::api_settings()
                .get("api_enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
            {
                let _ = api::start_api_server(app.handle());
            }
            features::start_watch_thread(app.handle().clone());
            let secs = app.state::<workers::AppState>().idle_unload_secs;
            if secs > 0 {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    let interval = Duration::from_secs((secs / 2).clamp(1, 30));
                    loop {
                        std::thread::sleep(interval);
                        let st = handle.state::<workers::AppState>();
                        workers::reap_idle_workers(&st);
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            workers::generate,
            workers::generate_segments,
            workers::stop,
            workers::unload_workers,
            workers::worker_status,
            audio::list_outputs,
            audio::delete_output,
            audio::read_audio_base64,
            audio::open_outputs_folder,
            voices::list_voices,
            storage::pick_audio_file,
            voices::add_voice,
            voices::update_voice,
            voices::delete_voice,
            storage::store_get,
            storage::store_save,
            storage::notify,
            storage::pick_file,
            storage::read_text_file,
            storage::polish_text_cli,
            storage::generate_dialog_cli,
            storage::list_ai_models,
            audio::export_audio,
            audio::process_audio,
            audio::list_phonon_voices,
            audio::list_loras,
            audio::concat_intro_outro,
            audio::mix_music,
            workers::regenerate_scene,
            voices::start_recording,
            voices::stop_recording,
            voices::mic_permission_status,
            voices::open_mic_settings,
            voices::transcribe_audio,
            api::api_status,
            api::api_set_enabled,
            features::karaoke_export,
            features::export_karaoke_video,
            features::timeline_export,
            features::project_create,
            features::project_delete,
            features::project_assign,
            features::script_version_save,
            features::model_manager_info,
            features::delete_component,
            features::check_update
        ])
        .run(tauri::generate_context!())
        .expect("error saat menjalankan NaraSuara");
}
