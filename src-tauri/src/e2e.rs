use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use crate::config::{AppConfig, AppMode};

const AUDIO_VAR: &str = "SAYTYPE_E2E_AUDIO";
const EXPECT_VAR: &str = "SAYTYPE_E2E_EXPECT";
const MODE_VAR: &str = "SAYTYPE_E2E_MODE";
const TIMEOUT_VAR: &str = "SAYTYPE_E2E_TIMEOUT_SECS";
const DEFAULT_TIMEOUT_SECS: u64 = 900;

static CHILD_PIDS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

pub fn audio_path() -> Option<String> {
    std::env::var(AUDIO_VAR).ok().filter(|p| !p.is_empty())
}

pub fn is_enabled() -> bool {
    audio_path().is_some()
}

pub fn register_child(pid: u32) {
    if !is_enabled() {
        return;
    }
    if let Ok(mut pids) = CHILD_PIDS.lock() {
        pids.push(pid);
    }
}

fn kill_registered_children() {
    let Ok(pids) = CHILD_PIDS.lock() else {
        return;
    };
    for pid in pids.iter() {
        #[cfg(unix)]
        let _ = std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status();
        #[cfg(windows)]
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F"])
            .status();
    }
}

pub fn apply_mode_override(mut config: AppConfig) -> AppConfig {
    static OVERRIDE: OnceLock<Option<AppMode>> = OnceLock::new();

    let mode = OVERRIDE.get_or_init(|| {
        if !is_enabled() {
            return None;
        }
        let requested = std::env::var(MODE_VAR).unwrap_or_else(|_| "local".to_string());
        let mode = match requested.to_lowercase().as_str() {
            "local" => AppMode::Local,
            "client" | "client_only" | "clientonly" => AppMode::ClientOnly,
            "server" | "server_only" | "serveronly" => AppMode::ServerOnly,
            other => {
                eprintln!("[E2E] FAIL: unknown {}={:?}", MODE_VAR, other);
                std::process::exit(1);
            }
        };
        println!("[E2E] Forcing transcription mode to {:?}", mode);
        Some(mode)
    });

    if let Some(mode) = mode {
        config.mode = *mode;
        config.server_port = Some(crate::config::DEFAULT_SERVER_PORT);
    }
    config
}

pub fn spawn_watchdog() {
    let secs = std::env::var(TIMEOUT_VAR)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_TIMEOUT_SECS);

    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(secs));
        eprintln!("[E2E] FAIL: timed out after {}s", secs);
        finish(1);
    });
}

fn normalize(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn finish(code: i32) -> ! {
    crate::sidecar::shutdown();
    kill_registered_children();
    std::process::exit(code)
}

pub async fn run(app_handle: &tauri::AppHandle, audio_path: &str) {
    if crate::config::running_mode() == AppMode::ServerOnly {
        println!("[E2E] Server mode: serving until killed");
        return;
    }

    println!("[E2E] Transcribing {}", audio_path);

    if !std::path::Path::new(audio_path).exists() {
        eprintln!("[E2E] FAIL: audio file not found: {}", audio_path);
        finish(1);
    }

    let text = match crate::transcriber::transcribe(app_handle, audio_path).await {
        Ok(text) => text,
        Err(e) => {
            eprintln!("[E2E] FAIL: transcription error: {}", e);
            finish(1);
        }
    };

    println!("[E2E] TRANSCRIPT: {}", text);

    if let Ok(expected) = std::env::var(EXPECT_VAR) {
        if normalize(&text) != normalize(&expected) {
            eprintln!("[E2E] FAIL: expected {:?}, got {:?}", expected, text);
            finish(1);
        }
        println!("[E2E] Transcript matches expected text.");
    }

    println!("[E2E] PASS");
    finish(0)
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn normalize_ignores_case_and_punctuation() {
        assert_eq!(
            normalize("The quick brown fox jumps over the lazy dog."),
            normalize("the quick brown fox jumps over the lazy dog")
        );
    }

    #[test]
    fn normalize_collapses_whitespace() {
        assert_eq!(normalize("  hello   world \n"), "hello world");
    }

    #[test]
    fn normalize_splits_punctuation_joined_words() {
        assert_eq!(normalize("twenty-one"), "twenty one");
        assert_eq!(normalize("don't"), "don t");
    }

    #[test]
    fn normalize_distinguishes_different_words() {
        assert_ne!(normalize("hello world"), normalize("hello there"));
    }
}
