use core_foundation::base::TCFType;
use core_foundation::runloop::kCFRunLoopCommonModes;
use core_foundation_sys::runloop::{CFRunLoopAddSource, CFRunLoopGetMain};
use core_graphics::event::{
    CGEvent, CGEventFlags, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventType, CallbackResult, EventField,
};
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
use tauri::Manager;

use super::recording::set_hotkey_held;
use crate::{config, AppState};

lazy_static::lazy_static! {
    static ref HELD_KEYS: Mutex<HashSet<i64>> = Mutex::new(HashSet::new());
}

pub fn clear_held_keys(app_handle: &tauri::AppHandle) {
    if let Ok(mut held) = HELD_KEYS.lock() {
        held.clear();
    }
    set_hotkey_held(app_handle, false);
}

static TAP_MACH_PORT: OnceLock<usize> = OnceLock::new();

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventTapEnable(tap: *mut std::ffi::c_void, enable: bool);
}

fn reenable_tap() {
    if let Some(&port_addr) = TAP_MACH_PORT.get() {
        println!("[HOTKEY] Re-enabling event tap...");
        unsafe {
            CGEventTapEnable(port_addr as *mut std::ffi::c_void, true);
        }
    }
}

pub fn setup_event_tap(app_handle: tauri::AppHandle) -> Result<(), String> {
    println!("[HOTKEY] Creating CGEventTap...");
    let ax_trusted = crate::text_insertion::check_accessibility_permission();
    println!("[HOTKEY] AXIsProcessTrusted: {}", ax_trusted);

    let tap = CGEventTap::new(
        CGEventTapLocation::HID,
        CGEventTapPlacement::HeadInsertEventTap,
        CGEventTapOptions::ListenOnly,
        vec![
            CGEventType::KeyDown,
            CGEventType::KeyUp,
            CGEventType::FlagsChanged,
        ],
        move |_proxy, event_type, event| {
            if matches!(
                event_type,
                CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
            ) {
                println!("[HOTKEY] Event tap was disabled by macOS, re-enabling...");
                reenable_tap();
                return CallbackResult::Keep;
            }

            handle_event(&app_handle, event_type, event);
            CallbackResult::Keep
        },
    )
    .map_err(|e| {
        let msg = format!(
            "Failed to create event tap. AXIsProcessTrusted={}, Error: {:?}",
            crate::text_insertion::check_accessibility_permission(),
            e
        );
        eprintln!("[HOTKEY] {}", msg);
        msg
    })?;

    let port_addr = tap.mach_port().as_concrete_TypeRef() as usize;
    let _ = TAP_MACH_PORT.set(port_addr);

    tap.enable();

    let run_loop_source = tap
        .mach_port()
        .create_runloop_source(0)
        .map_err(|_| "Failed to create run loop source")?;

    unsafe {
        let main_run_loop = CFRunLoopGetMain();
        CFRunLoopAddSource(
            main_run_loop,
            run_loop_source.as_concrete_TypeRef(),
            kCFRunLoopCommonModes,
        );
    }

    std::mem::forget(tap);
    std::mem::forget(run_loop_source);

    println!("[HOTKEY] Event tap attached to main run loop");
    Ok(())
}

fn handle_event(app_handle: &tauri::AppHandle, event_type: CGEventType, event: &CGEvent) {
    let keycode = event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE);
    let flags = event.get_flags();

    let required_keycodes = match app_handle.try_state::<AppState>() {
        Some(state) => match state.current_hotkey.lock() {
            Ok(hotkey) => hotkey.required_keycodes(),
            Err(_) => return,
        },
        None => return,
    };

    match event_type {
        CGEventType::FlagsChanged => {
            let is_pressed = is_modifier_pressed(keycode, flags);

            update_held_key(keycode, is_pressed);
        }
        CGEventType::KeyDown | CGEventType::KeyUp if !config::is_modifier_keycode(keycode) => {
            update_held_key(keycode, matches!(event_type, CGEventType::KeyDown));
        }
        _ => {}
    }

    let all_held = match HELD_KEYS.lock() {
        Ok(held) => required_keycodes.iter().all(|kc| held.contains(kc)),
        Err(_) => false,
    };

    set_hotkey_held(app_handle, all_held);
}

fn is_modifier_pressed(keycode: i64, flags: CGEventFlags) -> bool {
    match keycode {
        54 | 55 => flags.contains(CGEventFlags::CGEventFlagCommand),
        56 | 60 => flags.contains(CGEventFlags::CGEventFlagShift),
        58 | 61 => flags.contains(CGEventFlags::CGEventFlagAlternate),
        59 | 62 => flags.contains(CGEventFlags::CGEventFlagControl),
        57 => flags.contains(CGEventFlags::CGEventFlagAlphaShift),
        63 => flags.contains(CGEventFlags::CGEventFlagSecondaryFn),
        _ => false,
    }
}

fn update_held_key(keycode: i64, pressed: bool) {
    if let Ok(mut held) = HELD_KEYS.lock() {
        if pressed {
            held.insert(keycode);
        } else {
            held.remove(&keycode);
        }
    }
}
