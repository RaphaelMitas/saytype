use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::Emitter;
use tokio::sync::broadcast;

use crate::config::{load_config, running_mode, AppMode};
use crate::{audio, history, updater, vocab, wyoming};

pub struct Reply {
    pub value: Value,
    pub audio: Vec<u8>,
}

#[derive(Clone)]
pub struct Change {
    pub event: String,
    pub payload: Value,
}

pub const CHANGE_EVENTS: [&str; 4] = [
    "history-changed",
    "words-changed",
    "vocab-status",
    "server-update-status",
];

pub const REFETCHED_FROM_THE_SERVER: [&str; 3] =
    ["history-changed", "words-changed", "server-update-status"];

pub const UNKNOWN_COMMAND: &str = "Saytype doesn't know the command";

static CHANGES: LazyLock<broadcast::Sender<Change>> = LazyLock::new(|| broadcast::channel(64).0);

pub fn changes() -> broadcast::Receiver<Change> {
    CHANGES.subscribe()
}

pub fn notify(app_handle: &tauri::AppHandle, event: &str, payload: impl Serialize) {
    let payload = serde_json::to_value(payload).unwrap_or(Value::Null);
    let _ = app_handle.emit(event, &payload);
    share(event, payload);
}

pub fn share(event: &str, payload: impl Serialize) {
    let _ = CHANGES.send(Change {
        event: event.to_string(),
        payload: serde_json::to_value(payload).unwrap_or(Value::Null),
    });
}

fn arg<T: DeserializeOwned>(args: &Value, name: &str) -> Result<T, String> {
    serde_json::from_value(args.get(name).cloned().unwrap_or(Value::Null))
        .map_err(|_| format!("`{name}` is missing or not what the command expects"))
}

fn value(result: impl Serialize) -> Result<Reply, String> {
    Ok(Reply {
        value: serde_json::to_value(result).map_err(|e| e.to_string())?,
        audio: Vec::new(),
    })
}

fn recording(audio: Vec<u8>) -> Result<Reply, String> {
    Ok(Reply {
        value: Value::Null,
        audio,
    })
}

fn run(
    app_handle: &tauri::AppHandle,
    command: &str,
    args: &Value,
    audio: Vec<u8>,
) -> Result<Reply, String> {
    let text = |name| arg::<String>(args, name);
    match command {
        "get_history" => value(history::get()?),
        "set_keep_history" => value(history::set_keep(app_handle, arg(args, "keep")?)?),
        "delete_history_entry" => value(history::delete(app_handle, &text("id")?)?),
        "clear_history" => value(history::clear_all(app_handle)?),
        "history_audio" => recording(history::recording(&text("id")?)?),
        "teach_from_history" => value(vocab::teach_from_history(
            app_handle,
            &text("id")?,
            &text("text")?,
            arg(args, "words")?,
        )?),
        "get_words" => value(vocab::get_words()?),
        "get_vocab_status" => value(vocab::get_vocab_status()),
        "add_word" => value(vocab::add_word(app_handle, &text("word")?)?),
        "remove_word" => value(vocab::remove_word(app_handle, &text("word")?)?),
        "set_say_as" => value(vocab::set_say_as(
            app_handle,
            &text("word")?,
            arg(args, "say_as")?,
        )?),
        "add_example" => value(vocab::add_recorded_example(
            app_handle,
            &text("text")?,
            &audio,
        )?),
        "delete_example" => value(vocab::delete_example(app_handle, &text("id")?)?),
        "example_audio" => recording(vocab::example_recording(&text("id")?)?),
        "retry_training" => {
            vocab::train_if_needed(app_handle);
            value(())
        }
        "get_update_status" => value(updater::status()),
        "check_for_updates" => {
            let app_handle = app_handle.clone();
            tauri::async_runtime::spawn(
                async move { updater::check_and_download(&app_handle).await },
            );
            value(())
        }
        "install_update" => value(updater::restart_to_update(app_handle)?),
        _ => Err(format!("{UNKNOWN_COMMAND} {command}")),
    }
}

pub async fn call(
    app_handle: &tauri::AppHandle,
    command: &str,
    args: Value,
    audio: Vec<u8>,
) -> Result<Reply, String> {
    if running_mode() == AppMode::ClientOnly {
        return wyoming::store(load_config().server_address()?, command, args, audio)
            .await
            .map_err(|e| e.to_string());
    }
    let app_handle = app_handle.clone();
    let command = command.to_string();
    tauri::async_runtime::spawn_blocking(move || run(&app_handle, &command, &args, audio))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn store(
    app_handle: tauri::AppHandle,
    command: String,
    args: Value,
) -> Result<Value, String> {
    Ok(call(&app_handle, &command, args, Vec::new()).await?.value)
}

#[tauri::command]
pub async fn play_audio(
    app_handle: tauri::AppHandle,
    command: String,
    id: String,
) -> Result<(), String> {
    let reply = call(&app_handle, &command, json!({ "id": id }), Vec::new()).await?;
    let samples = audio::decode_wav(&reply.audio)?;
    let playing_for = Duration::from_secs_f32(audio::seconds(&samples) + 1.0);
    let clip = audio::TempWav::create(samples)?;
    audio::play_file(Path::new(&clip.path()))?;
    std::thread::spawn(move || {
        std::thread::sleep(playing_for);
        drop(clip);
    });
    Ok(())
}
