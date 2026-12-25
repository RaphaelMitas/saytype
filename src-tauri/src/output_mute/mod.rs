#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos::Output;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows::Output;

use std::sync::{Mutex, MutexGuard};

static MUTED_BY_US: Mutex<Vec<Output>> = Mutex::new(Vec::new());

fn muted_by_us() -> MutexGuard<'static, Vec<Output>> {
    MUTED_BY_US.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn mute() -> bool {
    let mut muted_by_us = muted_by_us();
    let already_muted = muted_by_us.len();
    for output in Output::defaults() {
        match silence(&output) {
            Ok(true) => muted_by_us.push(output),
            Ok(false) => {}
            Err(e) => eprintln!("[AUDIO] Couldn't mute an output: {}", e),
        }
    }
    muted_by_us.len() > already_muted
}

fn silence(output: &Output) -> Result<bool, String> {
    if output.is_muted()? {
        return Ok(false);
    }
    output.set_muted(true)?;
    Ok(true)
}

pub fn restore() {
    muted_by_us().retain(|output| match output.set_muted(false) {
        Ok(()) => false,
        Err(e) => {
            eprintln!("[AUDIO] Couldn't unmute an output, will retry: {}", e);
            true
        }
    });
}
