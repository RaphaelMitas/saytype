import { invoke } from "@tauri-apps/api/core";
import { useCallback, useState } from "react";
import { useRefreshOnFocus } from "@/hooks/useRefreshOnFocus";

export type Platform = "macos" | "windows" | "unknown";

export type MicPermission = "granted" | "denied" | "undetermined" | "blocked";

export interface Permissions {
  microphone: MicPermission;
  accessibility: boolean;
  input_monitoring: boolean;
}

export type PrivacyPane = "microphone" | "accessibility" | "input_monitoring";

export async function checkPermissions(): Promise<Permissions> {
  return await invoke("check_permissions");
}

export async function openPrivacySettings(pane: PrivacyPane): Promise<void> {
  return await invoke("open_privacy_settings", { pane });
}

export function missingPermissions(permissions: Permissions, platform: Platform): string[] {
  const missing: string[] = [];
  if (permissions.microphone !== "granted") missing.push("Microphone");
  if (platform === "windows") return missing;
  if (!permissions.accessibility) missing.push("Accessibility");
  if (!permissions.input_monitoring) missing.push("Input Monitoring");
  return missing;
}

export function usePermissions() {
  const [permissions, setPermissions] = useState<Permissions | null>(null);

  const refresh = useCallback(async () => {
    setPermissions(await checkPermissions());
  }, []);

  const requestMicrophone = useCallback(async () => {
    const microphone = await invoke<MicPermission>("request_microphone_permission");
    setPermissions((prev) => prev && { ...prev, microphone });
  }, []);

  useRefreshOnFocus(refresh);

  return { permissions, refresh, requestMicrophone };
}
