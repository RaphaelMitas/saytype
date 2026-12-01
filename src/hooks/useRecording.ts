import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { useTauriEvent } from "@/hooks/useTauriEvent";

export type RecordingState = "initializing" | "idle" | "recording" | "processing";

export type SidecarStatus =
  | { state: "loading" }
  | { state: "ready" }
  | { state: "failed"; error: string };

export interface Transcription {
  text: string;
  raw: string;
  error: string | null;
}

export interface UseRecordingResult {
  state: RecordingState;
  lastTranscription: Transcription | null;
  lastError: string | null;
}

export function useRecording(): UseRecordingResult {
  const [sidecar, setSidecar] = useState<SidecarStatus>({ state: "loading" });
  const [activity, setActivity] = useState<Exclude<RecordingState, "initializing">>("idle");
  const [lastTranscription, setLastTranscription] = useState<Transcription | null>(null);
  const [dictationError, setDictationError] = useState<string | null>(null);

  // An earlier dictation can finish while the next one is already recording
  const settle = () => setActivity((current) => (current === "recording" ? current : "idle"));

  useEffect(() => {
    invoke<SidecarStatus>("get_sidecar_status").then((fetched) =>
      setSidecar((fromEvent) => (fromEvent.state === "loading" ? fetched : fromEvent)),
    );
  }, []);

  useTauriEvent<SidecarStatus>("sidecar-status", setSidecar);
  useTauriEvent("recording-started", () => {
    setActivity("recording");
    setDictationError(null);
  });
  useTauriEvent("transcription-started", () => setActivity("processing"));
  useTauriEvent<Transcription>("transcription-complete", (transcription) => {
    settle();
    setLastTranscription(transcription);
  });
  useTauriEvent<string>("transcription-error", (error) => {
    settle();
    setDictationError(error);
  });

  return {
    state: sidecar.state !== "loading" || activity === "recording" ? activity : "initializing",
    lastTranscription,
    lastError: dictationError ?? (sidecar.state === "failed" ? sidecar.error : null),
  };
}
