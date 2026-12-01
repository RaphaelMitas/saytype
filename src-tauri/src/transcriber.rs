use std::sync::Arc;
use tauri::Emitter;

use crate::config::{load_config, AppMode, DEFAULT_SERVER_PORT};
use crate::wyoming::ClientError;
use crate::{sidecar, wyoming};

/// Transcribe audio, routing to local sidecar or remote server based on config.
pub async fn transcribe(app_handle: &tauri::AppHandle, audio_path: &str) -> Result<String, String> {
    let config = load_config();
    match config.mode {
        AppMode::Local => sidecar::transcribe(app_handle, audio_path).await,
        AppMode::ClientOnly => {
            let server = config
                .server_url
                .as_deref()
                .ok_or("No server address configured")?;
            wyoming::transcribe(server, audio_path)
                .await
                .map_err(|e| e.to_string())
        }
        AppMode::ServerOnly => Err("Server mode — recording disabled".to_string()),
    }
}

#[cfg(target_os = "macos")]
fn stop_http_sidecar_left_by_saytype_1() {
    let _ = std::process::Command::new("pkill")
        .args(["-f", "transcribe-server.* --http"])
        .status();
}

/// Initialize the transcription backend (local sidecar, remote server, or serving the network).
pub async fn initialize(app_handle: &tauri::AppHandle) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    stop_http_sidecar_left_by_saytype_1();

    let config = load_config();
    match config.mode {
        AppMode::Local => sidecar::start(app_handle).await,
        AppMode::ClientOnly => {
            let server = config
                .server_url
                .clone()
                .ok_or("No server address configured for client mode")?;

            let _ = app_handle.emit("sidecar-loading", ());
            println!("[TRANSCRIBER] Waiting for the server at {}...", server);

            for attempt in 1..=60 {
                match wyoming::describe(&server).await {
                    Ok(found) => {
                        println!("[TRANSCRIBER] Connected to {}", found);
                        crate::set_sidecar_ready(app_handle, true);
                        return Ok(());
                    }
                    Err(e @ ClientError::NotSaytype2) => return Err(e.to_string()),
                    Err(e) => println!("[TRANSCRIBER] Attempt {}/60: {}", attempt, e),
                }
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }

            Err("Timed out waiting for the server to become ready".to_string())
        }
        AppMode::ServerOnly => {
            sidecar::start(app_handle).await?;

            let port = config.server_port.unwrap_or(DEFAULT_SERVER_PORT);
            let listener = wyoming::listen(port)?;
            let app_handle = app_handle.clone();
            tauri::async_runtime::spawn(wyoming::serve(
                listener,
                Arc::new(move |audio_path| {
                    let app_handle = app_handle.clone();
                    Box::pin(async move { sidecar::transcribe(&app_handle, &audio_path).await })
                }),
            ));

            println!("[TRANSCRIBER] Serving Wyoming on port {}", port);
            Ok(())
        }
    }
}
