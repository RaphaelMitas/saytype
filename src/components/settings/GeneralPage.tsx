import { cn } from "cn";
import { Mic } from "lucide-react";
import { PageHeader } from "@/components/settings/PageHeader";
import { RowText } from "@/components/settings/RowText";
import { Section } from "@/components/settings/Section";
import { TranscriptBox } from "@/components/settings/TranscriptBox";
import { Button } from "@/components/ui/button";
import { Kbd } from "@/components/ui/kbd";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Switch } from "@/components/ui/switch";
import type { UseRecordingResult } from "@/hooks/useRecording";
import type { SelfTest } from "@/hooks/useSelfTest";
import { useSetting } from "@/hooks/useSetting";
import { getMuteWhileRecording, setMuteWhileRecording } from "@/lib/muteWhileRecording";
import { DEFAULT_PORT, type NetworkConfig } from "@/lib/network";
import { getPreviewStyle, type PreviewStyle, setPreviewStyle } from "@/lib/preview";

function joinNames(names: string[]): string {
  return names.length > 1
    ? `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`
    : names.join("");
}

const PREVIEW_STYLES: { value: PreviewStyle; label: string; hint: string }[] = [
  {
    value: "panel",
    label: "Panel",
    hint: "Up to three lines of what you're saying at the bottom of the screen.",
  },
  {
    value: "compact",
    label: "Compact",
    hint: "One line with the latest words at the bottom of the screen.",
  },
  { value: "off", label: "Off", hint: "Nothing on screen while you talk." },
];

function PreviewSetting() {
  const [style, setStyle] = useSetting(getPreviewStyle, setPreviewStyle);

  if (!style) return null;

  return (
    <Section label="Live preview">
      <SegmentedControl value={style} options={PREVIEW_STYLES} onChange={setStyle} />
      <p className="text-xs text-muted-foreground">
        {PREVIEW_STYLES.find((option) => option.value === style)?.hint}
      </p>
    </Section>
  );
}

function MuteSetting() {
  const [mute, setMute] = useSetting(getMuteWhileRecording, setMuteWhileRecording);

  if (mute === null) return null;

  return (
    <div className="flex items-center gap-3 rounded-xl border bg-card p-4">
      <RowText
        title="Mute computer audio while recording"
        description="Everything you're playing goes quiet while you hold the hotkey. So does the start sound."
      />
      <Switch
        aria-label="Mute computer audio while recording"
        checked={mute}
        onCheckedChange={setMute}
      />
    </div>
  );
}

interface GeneralPageProps extends UseRecordingResult {
  selfTest: SelfTest;
  network: NetworkConfig;
  hotkey: string;
  missingPermissions: string[];
  onFixPermissions: () => void;
}

export function GeneralPage({
  state,
  lastTranscription,
  lastError,
  selfTest,
  network,
  hotkey,
  missingPermissions,
  onFixPermissions,
}: GeneralPageProps) {
  const serverOnly = network.mode === "server_only";

  const status = (() => {
    switch (state) {
      case "initializing":
        if (network.mode === "client_only") {
          return network.server_url
            ? { label: "Connecting to server…", dot: "bg-warning" }
            : { label: "No server address configured", dot: "bg-muted-foreground" };
        }
        return { label: serverOnly ? "Starting server…" : "Loading model…", dot: "bg-warning" };
      case "recording":
        return { label: "Recording", dot: "bg-destructive animate-pulse" };
      case "processing":
        return { label: "Transcribing…", dot: "bg-primary" };
      default:
        if (network.mode === "client_only" && lastError) {
          return { label: "Not connected", dot: "bg-muted-foreground" };
        }
        if (serverOnly && lastError) {
          return { label: "Not serving", dot: "bg-muted-foreground" };
        }
        return { label: serverOnly ? "Serving" : "Ready", dot: "bg-success" };
    }
  })();

  const detail =
    network.mode === "local"
      ? "On-device"
      : network.mode === "client_only"
        ? (network.server_url ?? "Remote server")
        : `Port ${network.server_port ?? DEFAULT_PORT}`;

  return (
    <>
      <PageHeader
        title="General"
        description={
          serverOnly ? (
            "Serving transcription to Saytype clients and Home Assistant. The hotkey is off."
          ) : (
            <>
              Hold <Kbd>{hotkey}</Kbd> anywhere to dictate.
            </>
          )
        }
      />

      <div className="flex flex-col gap-3 rounded-xl border bg-card p-4">
        <div className="flex items-center gap-3">
          <span className={cn("size-2 shrink-0 rounded-full", status.dot)} />
          <RowText title={status.label} description={detail} />
          {!serverOnly && (
            <>
              <Button
                variant="ghost"
                size="sm"
                className="text-muted-foreground"
                disabled={state === "initializing"}
                onClick={selfTest.testSidecar}
              >
                Test sidecar
              </Button>
              <Button
                variant="outline"
                size="sm"
                disabled={selfTest.isRecording || state === "initializing"}
                onClick={selfTest.testRecording}
              >
                <Mic />
                {selfTest.isRecording ? "Recording…" : "Test recording"}
              </Button>
            </>
          )}
        </div>
        {selfTest.status && <p className="text-xs text-muted-foreground">{selfTest.status}</p>}
        {lastError && <p className="text-xs text-destructive">{lastError}</p>}
      </div>

      {missingPermissions.length > 0 && (
        <div className="flex items-center gap-3 rounded-xl border border-destructive/40 bg-card p-4">
          <RowText
            title={`${joinNames(missingPermissions)} ${missingPermissions.length > 1 ? "are" : "is"} off`}
            description={`Saytype can't record or paste until ${missingPermissions.length > 1 ? "they're" : "it's"} on.`}
          />
          <Button size="sm" onClick={onFixPermissions}>
            Fix
          </Button>
        </div>
      )}

      {!serverOnly && (
        <>
          <PreviewSetting />
          <MuteSetting />
        </>
      )}

      {lastTranscription && (
        <TranscriptBox label="Last transcription" text={lastTranscription.text} />
      )}
      {lastTranscription && lastTranscription.raw !== lastTranscription.text && (
        <TranscriptBox label="Before post-processing" text={lastTranscription.raw} />
      )}
      {lastTranscription?.error && (
        <p className="text-xs text-muted-foreground">
          Post-processing failed, so the raw transcript was pasted: {lastTranscription.error}
        </p>
      )}
    </>
  );
}
