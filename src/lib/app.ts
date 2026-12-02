import { invoke } from "@tauri-apps/api/core";

export async function restartApp(): Promise<boolean> {
  return await invoke("restart_app");
}
