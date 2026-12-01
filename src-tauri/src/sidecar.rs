use serde::Deserialize;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager};
use tokio::sync::Mutex;

#[derive(Deserialize)]
struct TranscribeResponse {
    success: bool,
    text: Option<String>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct StatusResponse {
    status: Option<String>,
}

struct SidecarProcess {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

static SIDECAR: LazyLock<Arc<Mutex<Option<SidecarProcess>>>> = LazyLock::new(Default::default);

pub fn get_sidecar_path(app_handle: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    // Sidecar naming convention: name-target_triple (production) or just name (development)
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    let sidecar_name_full = "transcribe-server-aarch64-apple-darwin";
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    let sidecar_name_full = "transcribe-server-x86_64-apple-darwin";
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    let sidecar_name_full = "transcribe-server-x86_64-pc-windows-msvc.exe";
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    let sidecar_name_full = "transcribe-server-x86_64-unknown-linux-gnu";

    let sidecar_name_short = if cfg!(windows) {
        "transcribe-server.exe"
    } else {
        "transcribe-server"
    };

    let exe_dir = std::env::current_exe()
        .map_err(|e| format!("Failed to get exe path: {}", e))?
        .parent()
        .ok_or("No parent dir")?
        .to_path_buf();

    // Try development path first (just the name, no arch suffix)
    let dev_path = exe_dir.join(sidecar_name_short);
    if dev_path.exists() {
        return Ok(dev_path);
    }

    // Try production path (with arch suffix)
    let prod_path = exe_dir.join(sidecar_name_full);
    if prod_path.exists() {
        return Ok(prod_path);
    }

    // Try resource directory
    let resource_dir = app_handle
        .path()
        .resource_dir()
        .map_err(|e| format!("Failed to get resource dir: {}", e))?;

    let resource_path = resource_dir.join(sidecar_name_full);
    if resource_path.exists() {
        return Ok(resource_path);
    }

    Err(format!(
        "Sidecar not found at {:?}, {:?}, or {:?}",
        dev_path, prod_path, resource_path
    ))
}

/// Reads the sidecar's startup handshake: `{"status": "loading"}` (optional)
/// followed by `{"status": "ready"}`.
fn wait_for_ready(
    reader: &mut BufReader<ChildStdout>,
    app_handle: &tauri::AppHandle,
) -> Result<(), String> {
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .map_err(|e| format!("Failed to read from sidecar: {}", e))?;

    let response: StatusResponse = serde_json::from_str(&line)
        .map_err(|e| format!("Failed to parse status response: {} - got: {}", e, line))?;

    if response.status.as_deref() == Some("loading") {
        println!("[SIDECAR] Model is loading...");
        let _ = app_handle.emit("sidecar-loading", ());

        line.clear();
        reader
            .read_line(&mut line)
            .map_err(|e| format!("Failed to read ready signal from sidecar: {}", e))?;

        let ready_response: StatusResponse = serde_json::from_str(&line)
            .map_err(|e| format!("Failed to parse ready response: {} - got: {}", e, line))?;

        if ready_response.status.as_deref() != Some("ready") {
            return Err(format!("Expected 'ready' status, got: {}", line));
        }
    } else if response.status.as_deref() != Some("ready") {
        return Err(format!("Unexpected sidecar response: {}", line));
    }

    Ok(())
}

fn reap(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn load(app_handle: &tauri::AppHandle) -> Result<SidecarProcess, String> {
    crate::set_sidecar_ready(app_handle, false);
    let program = get_sidecar_path(app_handle)?;

    println!("[SIDECAR] Spawning: {:?}", program);

    let mut child = std::process::Command::new(&program)
        .args(crate::vocab::serving_args()?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| format!("Failed to spawn sidecar: {}", e))?;

    crate::e2e::register_child(child.id());

    let ready = child
        .stdin
        .take()
        .zip(child.stdout.take())
        .ok_or_else(|| "Failed to open the sidecar's pipes".to_string())
        .and_then(|(stdin, stdout)| {
            let mut stdout = BufReader::new(stdout);
            wait_for_ready(&mut stdout, app_handle)?;
            Ok((stdin, stdout))
        });

    match ready {
        Ok((stdin, stdout)) => {
            println!("Sidecar is ready");
            crate::set_sidecar_ready(app_handle, true);
            Ok(SidecarProcess {
                child,
                stdin,
                stdout,
            })
        }
        Err(e) => {
            reap(child);
            Err(e)
        }
    }
}

fn reload(app_handle: &tauri::AppHandle) -> Result<SidecarProcess, String> {
    load(app_handle).inspect_err(|e| {
        let _ = app_handle.emit("sidecar-error", e);
    })
}

pub async fn start(app_handle: &tauri::AppHandle) -> Result<(), String> {
    let mut sidecar = Arc::clone(&SIDECAR).lock_owned().await;
    let app_handle = app_handle.clone();
    tauri::async_runtime::spawn_blocking(move || {
        *sidecar = Some(load(&app_handle)?);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Stops the sidecar, asking politely first. Safe to call when none is running.
///
/// Only try-locks: transcribe() holds the SIDECAR lock across a blocking read,
/// so a wedged sidecar would deadlock any caller that waited for it — exactly
/// the state the E2E watchdog calls this from. When the lock is contended the
/// caller must clean up by PID instead (see e2e::finish).
pub fn shutdown() {
    let Ok(mut sidecar) = SIDECAR.try_lock() else {
        return;
    };
    let Some(mut process) = sidecar.take() else {
        return;
    };

    let _ = writeln!(process.stdin, "{}", serde_json::json!({"command": "quit"}));
    let _ = process.stdin.flush();
    drop(process.stdin);

    // Poll briefly for a clean exit before resorting to SIGKILL.
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        match process.child.try_wait() {
            Ok(Some(_)) => return,
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => break,
        }
    }

    let _ = process.child.kill();
    let _ = process.child.wait();
}

fn request(process: &mut SidecarProcess, audio_path: &str) -> Result<TranscribeResponse, String> {
    let command = serde_json::json!({
        "command": "transcribe",
        "audio_path": audio_path
    });
    writeln!(process.stdin, "{}", command)
        .and_then(|_| process.stdin.flush())
        .map_err(|e| format!("The sidecar stopped: {}", e))?;

    let mut line = String::new();
    process
        .stdout
        .read_line(&mut line)
        .map_err(|e| format!("The sidecar stopped: {}", e))?;
    serde_json::from_str(&line).map_err(|_| format!("The sidecar stopped answering: {:?}", line))
}

pub async fn transcribe(app_handle: &tauri::AppHandle, audio_path: &str) -> Result<String, String> {
    let mut sidecar = Arc::clone(&SIDECAR).lock_owned().await;
    let app_handle = app_handle.clone();
    let audio_path = audio_path.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let mut process = match sidecar.take() {
            Some(process) => process,
            None => reload(&app_handle)?,
        };
        match request(&mut process, &audio_path) {
            Ok(response) => {
                *sidecar = Some(process);
                if response.success {
                    response
                        .text
                        .ok_or_else(|| "No text in response".to_string())
                } else {
                    Err(response
                        .error
                        .unwrap_or_else(|| "Unknown error".to_string()))
                }
            }
            Err(stopped) => {
                reap(process.child);
                tauri::async_runtime::spawn_blocking(move || {
                    *sidecar = reload(&app_handle).ok();
                });
                Err(stopped)
            }
        }
    })
    .await
    .map_err(|e| e.to_string())?
}
