#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos::Output;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows::Output;

use std::sync::{Mutex, MutexGuard};

static MUTED_BY_US: Mutex<Option<Output>> = Mutex::new(None);

fn muted_by_us() -> MutexGuard<'static, Option<Output>> {
    MUTED_BY_US.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn mute() -> bool {
    match mute_default_output() {
        Ok(muted) => muted,
        Err(e) => {
            eprintln!("[AUDIO] Couldn't mute the output: {}", e);
            false
        }
    }
}

fn mute_default_output() -> Result<bool, String> {
    let mut muted_by_us = muted_by_us();
    let output = Output::current_default()?;
    if output.is_muted()? {
        return Ok(false);
    }
    output.set_muted(true)?;
    *muted_by_us = Some(output);
    Ok(true)
}

pub fn restore() {
    if let Some(output) = muted_by_us().take() {
        if let Err(e) = output.set_muted(false) {
            eprintln!("[AUDIO] Couldn't unmute the output: {}", e);
        }
    }
}
