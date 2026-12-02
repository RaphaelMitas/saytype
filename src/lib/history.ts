import { playAudio, store } from "@/lib/store";

export interface HistoryEntry {
  id: string;
  at_ms: number;
  text: string;
  sender: string | null;
}

export interface History {
  keep: boolean;
  entries: HistoryEntry[];
}

export async function getHistory(): Promise<History> {
  return await store("get_history");
}

export async function setKeepHistory(keep: boolean): Promise<void> {
  await store("set_keep_history", { keep });
}

export async function deleteHistoryEntry(id: string): Promise<void> {
  await store("delete_history_entry", { id });
}

export async function clearHistory(): Promise<void> {
  await store("clear_history");
}

export async function playHistoryEntry(id: string): Promise<void> {
  await playAudio("history_audio", id);
}

export async function teachFromHistory(
  id: string,
  text: string,
  words: string[],
): Promise<{ example_saved: boolean }> {
  return await store("teach_from_history", { id, text, words });
}
