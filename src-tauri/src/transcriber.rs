use std::sync::Arc;

use crate::config::{load_config, AppConfig, AppMode, DEFAULT_SERVER_PORT};
use crate::wyoming::ClientError;
use crate::{sidecar, wyoming, SidecarStatus};

fn server_address(config: &AppConfig) -> Result<&str, String> {
    config
        .server_url
        .as_deref()
        .ok_or_else(|| "No server address configured".to_string())
}

/// Transcribe audio, routing to local sidecar or remote server based on config.
pub async fn transcribe(app_handle: &tauri::AppHandle, audio_path: &str) -> Result<String, String> {
    let config = load_config();
    match config.mode {
        AppMode::Local => sidecar::transcribe(app_handle, audio_path).await,
        AppMode::ClientOnly => {
            let text = wyoming::transcribe(server_address(&config)?, audio_path)
                .await
                .map_err(|e| e.to_string())?;
            crate::set_sidecar_status(app_handle, SidecarStatus::Ready);
            Ok(text)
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
            let server = server_address(&config)?;
            println!("[TRANSCRIBER] Waiting for the server at {}...", server);

            for attempt in 1..=60 {
                match wyoming::describe(server).await {
                    Ok(found) => {
                        println!("[TRANSCRIBER] Connected to {}", found);
                        crate::set_sidecar_status(app_handle, SidecarStatus::Ready);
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
            let listeners = wyoming::listen(port)?;
            let app_handle = app_handle.clone();
            wyoming::serve(
                listeners,
                Arc::new(move |audio_path| {
                    let app_handle = app_handle.clone();
                    Box::pin(async move { sidecar::transcribe(&app_handle, &audio_path).await })
                }),
            );

            println!("[TRANSCRIBER] Serving Wyoming on port {}", port);
            Ok(())
        }
    }
}
