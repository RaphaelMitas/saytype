use std::time::Duration;
use tauri::Emitter;

use crate::config::{load_config, AppMode, DEFAULT_SERVER_PORT};
use crate::wyoming::ClientError;
use crate::{history, sidecar, store, wyoming, SidecarStatus};

fn follow_the_servers_store(app_handle: &tauri::AppHandle, server: &str) {
    let app_handle = app_handle.clone();
    let server = server.to_string();
    tauri::async_runtime::spawn(async move {
        loop {
            let lost = wyoming::follow_changes(&server, |event, payload| {
                let _ = app_handle.emit(event, payload);
            })
            .await;
            let retry_in = match lost {
                ClientError::NoSharedStore | ClientError::NotSaytype2 => Duration::from_secs(60),
                _ => Duration::from_secs(5),
            };
            tokio::time::sleep(retry_in).await;
        }
    });
}

/// Transcribe audio, routing to local sidecar or remote server based on config.
pub async fn transcribe(app_handle: &tauri::AppHandle, audio_path: &str) -> Result<String, String> {
    let config = load_config();
    match config.mode {
        AppMode::Local => sidecar::transcribe(app_handle, audio_path).await,
        AppMode::ClientOnly => {
            let text = wyoming::transcribe(config.server_address()?, audio_path)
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
            let server = config.server_address()?;
            follow_the_servers_store(app_handle, server);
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
                tokio::time::sleep(Duration::from_secs(2)).await;
            }

            Err("Timed out waiting for the server to become ready".to_string())
        }
        AppMode::ServerOnly => {
            sidecar::start(app_handle).await?;

            let port = config.server_port.unwrap_or(DEFAULT_SERVER_PORT);
            let listeners = wyoming::listen(port)?;
            let (transcribing, storing) = (app_handle.clone(), app_handle.clone());
            wyoming::serve(
                listeners,
                wyoming::Server {
                    transcribe: Box::new(move |utterance| {
                        let app_handle = transcribing.clone();
                        Box::pin(async move {
                            let text = sidecar::transcribe(&app_handle, &utterance.wav).await?;
                            if !text.is_empty() {
                                history::keep(
                                    &app_handle,
                                    std::path::Path::new(&utterance.wav),
                                    &text,
                                    Some(&utterance.sender),
                                );
                            }
                            Ok(text)
                        })
                    }),
                    store: Box::new(move |command, args, audio| {
                        let app_handle = storing.clone();
                        Box::pin(
                            async move { store::call(&app_handle, &command, args, audio).await },
                        )
                    }),
                    changes: Box::new(store::changes),
                },
            );

            println!("[TRANSCRIBER] Serving Wyoming on port {}", port);
            Ok(())
        }
    }
}
