import { invoke } from "@tauri-apps/api/core";

export async function getMuteWhileRecording(): Promise<boolean> {
  return await invoke("get_mute_while_recording");
}

export async function setMuteWhileRecording(mute: boolean): Promise<void> {
  await invoke("set_mute_while_recording", { mute });
}
