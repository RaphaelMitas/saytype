use std::collections::HashSet;
use std::sync::Mutex;
use tauri::Manager;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, SetWindowsHookExW, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
    KBDLLHOOKSTRUCT_FLAGS, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use super::recording::set_hotkey_held;
use crate::AppState;

lazy_static::lazy_static! {
    static ref HELD_KEYS: Mutex<HashSet<i64>> = Mutex::new(HashSet::new());
    static ref APP_HANDLE: Mutex<Option<tauri::AppHandle>> = Mutex::new(None);
}

pub fn clear_held_keys(app_handle: &tauri::AppHandle) {
    if let Ok(mut held) = HELD_KEYS.lock() {
        held.clear();
    }
    set_hotkey_held(app_handle, false);
}

pub fn setup_event_tap(app_handle: tauri::AppHandle) -> Result<(), String> {
    println!("[HOTKEY] Setting up Windows keyboard hook...");

    {
        let mut handle = APP_HANDLE.lock().map_err(|e| e.to_string())?;
        *handle = Some(app_handle);
    }

    std::thread::spawn(|| unsafe {
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), None, 0);
        match hook {
            Ok(h) => {
                println!("[HOTKEY] Keyboard hook installed");
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
                let _ = UnhookWindowsHookEx(h);
            }
            Err(e) => {
                eprintln!("[HOTKEY] Failed to install keyboard hook: {:?}", e);
            }
        }
    });

    println!("[HOTKEY] Windows keyboard hook thread started");
    Ok(())
}

unsafe extern "system" fn keyboard_hook_proc(
    n_code: i32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    if n_code >= 0 {
        let kb_struct = &*(l_param.0 as *const KBDLLHOOKSTRUCT);
        let vk_code = kb_struct.vkCode as i64;
        let msg = w_param.0 as u32;

        let vk_code = disambiguate_vk(vk_code, kb_struct);

        let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;

        if is_down || is_up {
            update_held_key(vk_code, is_down);
            check_hotkey_state();
        }
    }

    CallNextHookEx(Some(HHOOK::default()), n_code, w_param, l_param)
}

fn disambiguate_vk(vk_code: i64, kb: &KBDLLHOOKSTRUCT) -> i64 {
    let extended = kb.flags.contains(KBDLLHOOKSTRUCT_FLAGS(1));
    match vk_code {
        0x10 => {
            if kb.scanCode == 0x36 {
                0xA1
            } else {
                0xA0
            }
        }
        0x11 => {
            if extended {
                0xA3
            } else {
                0xA2
            }
        }
        0x12 => {
            if extended {
                0xA5
            } else {
                0xA4
            }
        }
        other => other,
    }
}

fn update_held_key(vk_code: i64, pressed: bool) {
    if let Ok(mut held) = HELD_KEYS.lock() {
        if pressed {
            held.insert(vk_code);
        } else {
            held.remove(&vk_code);
        }
    }
}

fn check_hotkey_state() {
    let app_handle = match APP_HANDLE.lock() {
        Ok(guard) => match guard.as_ref() {
            Some(h) => h.clone(),
            None => return,
        },
        Err(_) => return,
    };

    let required_keycodes = match app_handle.try_state::<AppState>() {
        Some(state) => match state.current_hotkey.lock() {
            Ok(hotkey) => hotkey.required_keycodes(),
            Err(_) => return,
        },
        None => return,
    };

    let all_held = match HELD_KEYS.lock() {
        Ok(held) => required_keycodes.iter().all(|kc| held.contains(kc)),
        Err(_) => false,
    };

    set_hotkey_held(&app_handle, all_held);
}
