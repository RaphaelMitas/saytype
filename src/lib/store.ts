import { invoke } from "@tauri-apps/api/core";

export async function store<T>(command: string, args: Record<string, unknown> = {}): Promise<T> {
  return await invoke("store", { command, args });
}

export async function playAudio(command: "history_audio" | "example_audio", id: string) {
  await invoke("play_audio", { command, id });
}
