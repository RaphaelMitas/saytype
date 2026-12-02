import { invoke } from "@tauri-apps/api/core";
import { playAudio, store } from "@/lib/store";

export interface Example {
  id: string;
  text: string;
  source: "history" | "recorded";
}

export interface WordView {
  word: string;
  say_as: string | null;
  learned: boolean;
  examples: Example[];
}

export type VocabStatus =
  | { state: "idle" | "waiting" }
  | { state: "training"; progress: number }
  | { state: "failed"; message: string };

// Short and ordinary, so the word is the only unusual thing in the recording
const PROMPTS = [
  "Can you send me the notes about {W}?",
  "I talked to someone about {W} today.",
  "Let's look at {W} again tomorrow.",
  "The meeting about {W} moved to Friday.",
  "I just added {W} to the list.",
  "Do you know who is working on {W}?",
];

export function examplePrompt(word: string, attempt: number): string {
  return PROMPTS[attempt % PROMPTS.length].replace("{W}", word);
}

export async function getWords(): Promise<WordView[]> {
  return await store("get_words");
}

export async function getVocabStatus(): Promise<VocabStatus> {
  return await store("get_vocab_status");
}

export async function addWord(word: string): Promise<WordView[]> {
  return await store("add_word", { word });
}

export async function removeWord(word: string): Promise<WordView[]> {
  return await store("remove_word", { word });
}

export async function setSayAs(word: string, sayAs: string | null): Promise<WordView[]> {
  return await store("set_say_as", { word, say_as: sayAs });
}

export async function speakWord(word: WordView): Promise<void> {
  await invoke("speak_word", { spoken: word.say_as ?? word.word });
}

export async function startExampleRecording(): Promise<void> {
  await invoke("start_example_recording");
}

export async function finishExampleRecording(text: string): Promise<WordView[]> {
  return await invoke("finish_example_recording", { text });
}

export async function cancelExampleRecording(): Promise<void> {
  await invoke("cancel_example_recording");
}

export async function deleteExample(id: string): Promise<WordView[]> {
  return await store("delete_example", { id });
}

export async function playExample(id: string): Promise<void> {
  await playAudio("example_audio", id);
}

export async function retryTraining(): Promise<void> {
  await store("retry_training");
}
