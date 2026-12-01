import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { useTauriEvent } from "@/hooks/useTauriEvent";

export type RecordingState = "initializing" | "idle" | "recording" | "processing";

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
  const [ready, setReady] = useState(false);
  const [activity, setActivity] = useState<Exclude<RecordingState, "initializing">>("idle");
  const [lastTranscription, setLastTranscription] = useState<Transcription | null>(null);
  const [lastError, setLastError] = useState<string | null>(null);

  // An earlier dictation can finish while the next one is already recording
  const settle = () => setActivity((current) => (current === "recording" ? current : "idle"));

  useEffect(() => {
    invoke<boolean>("get_sidecar_ready").then((ready) => {
      if (ready) setReady(true);
    });
  }, []);

  useTauriEvent("sidecar-loading", () => setReady(false));
  useTauriEvent("sidecar-ready", () => {
    setReady(true);
    setLastError(null);
  });
  useTauriEvent("recording-started", () => {
    setActivity("recording");
    setLastError(null);
  });
  useTauriEvent("transcription-started", () => setActivity("processing"));
  useTauriEvent<Transcription>("transcription-complete", (transcription) => {
    settle();
    setLastTranscription(transcription);
  });
  useTauriEvent<string>("transcription-error", (error) => {
    settle();
    setLastError(error);
  });
  useTauriEvent<string>("sidecar-error", (error) => {
    setReady(true);
    setLastError(error);
  });

  return {
    state: ready || activity === "recording" ? activity : "initializing",
    lastTranscription,
    lastError,
  };
}
