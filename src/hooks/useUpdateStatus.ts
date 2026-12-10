import { invoke } from "@tauri-apps/api/core";
import { useStored } from "@/hooks/useStored";
import { store } from "@/lib/store";

export type UpdateStatus =
  | { state: "disabled" | "idle" | "checking" | "upToDate" }
  | { state: "downloading"; version: string; downloaded: number; total: number | null }
  | { state: "ready"; version: string }
  | { state: "error"; message: string };

async function getUpdateStatus(): Promise<UpdateStatus> {
  return await invoke("get_update_status");
}

export function useUpdateStatus(): UpdateStatus | null {
  return useStored("update-status", getUpdateStatus).value;
}

export async function checkForUpdates(): Promise<void> {
  await invoke("check_for_updates");
}

export async function installUpdate(): Promise<void> {
  await invoke("install_update");
}

export async function getServerUpdateStatus(): Promise<UpdateStatus> {
  return await store("get_update_status");
}

export async function checkServerForUpdates(): Promise<void> {
  await store("check_for_updates");
}

export async function installServerUpdate(): Promise<void> {
  await store("install_update");
}
