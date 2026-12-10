import { getVersion } from "@tauri-apps/api/app";
import { LoaderCircle } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import type { Platform } from "@/hooks/usePermissions";
import { useStored } from "@/hooks/useStored";
import {
  checkForUpdates,
  checkServerForUpdates,
  getServerUpdateStatus,
  installServerUpdate,
  type UpdateStatus,
} from "@/hooks/useUpdateStatus";
import type { NetworkMode } from "@/lib/network";
import appIcon from "../../../src-tauri/icons/128x128@2x.png";

const megabytes = (bytes: number) => Math.round(bytes / 1_000_000);

function statusText(update: UpdateStatus): string | null {
  switch (update.state) {
    case "checking":
      return "Checking for updates…";
    case "downloading":
      return update.total
        ? `Downloading ${update.version}… ${megabytes(update.downloaded)} of ${megabytes(update.total)} MB`
        : `Downloading ${update.version}…`;
    case "upToDate":
      return "Saytype is up to date";
    case "ready":
      return `Version ${update.version} is ready to install`;
    case "error":
      return `Couldn't update: ${update.message}`;
    default:
      return null;
  }
}

function UpdateSection({
  update,
  onCheck,
  onRestart,
}: {
  update: UpdateStatus;
  onCheck: () => Promise<void>;
  onRestart?: { label: string; run: () => Promise<void> };
}) {
  const [restarting, setRestarting] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const busy = update.state === "checking" || update.state === "downloading";
  const status = failure ?? statusText(update);

  const check = () => {
    setFailure(null);
    onCheck().catch((e) => setFailure(String(e)));
  };

  const restart = (run: () => Promise<void>) => {
    setFailure(null);
    setRestarting(true);
    run().catch((e) => {
      setFailure(String(e));
      setRestarting(false);
    });
  };

  return (
    <div className="flex flex-col items-center gap-2">
      {status && (
        <p
          className={
            failure || update.state === "error"
              ? "text-xs text-destructive"
              : "flex items-center gap-1.5 text-xs text-muted-foreground"
          }
        >
          {busy && !failure && <LoaderCircle className="size-3 animate-spin" />}
          {status}
        </p>
      )}
      {update.state !== "ready" && (
        <Button variant="outline" size="sm" disabled={busy} onClick={check}>
          Check for Updates
        </Button>
      )}
      {update.state === "ready" && onRestart && (
        <Button size="sm" disabled={restarting} onClick={() => restart(onRestart.run)}>
          {restarting ? "Restarting…" : onRestart.label}
        </Button>
      )}
    </div>
  );
}

function ServerUpdateSection() {
  const { value: update, unreachable } = useStored("server-update-status", getServerUpdateStatus);

  return (
    <div className="mt-3 flex flex-col items-center gap-2 border-t pt-4">
      <h2 className="text-sm font-medium">Server</h2>
      {unreachable && <p className="text-xs text-destructive">{unreachable}</p>}
      {!unreachable && update?.state === "disabled" && (
        <p className="text-xs text-muted-foreground">The server doesn't update itself.</p>
      )}
      {!unreachable && update && update.state !== "disabled" && (
        <UpdateSection
          update={update}
          onCheck={checkServerForUpdates}
          onRestart={{ label: "Restart Server to Update", run: installServerUpdate }}
        />
      )}
    </div>
  );
}

export function AboutPage({
  platform,
  mode,
  update,
}: {
  platform: Platform;
  mode: NetworkMode;
  update: UpdateStatus | null;
}) {
  const [version, setVersion] = useState<string | null>(null);

  useEffect(() => {
    getVersion().then(setVersion).catch(console.error);
  }, []);

  return (
    <div className="my-auto flex flex-col items-center gap-2 text-center">
      <img src={appIcon} alt="" className="size-24" />
      <h1 className="text-lg font-semibold">Saytype</h1>
      {version && <p className="text-sm text-muted-foreground">Version {version}</p>}
      <p className="text-sm text-muted-foreground">
        {platform === "windows"
          ? "Speech-to-text via a Saytype server."
          : "Offline speech-to-text powered by Parakeet MLX."}
      </p>
      {update && update.state !== "disabled" && (
        <div className="mt-3">
          <UpdateSection update={update} onCheck={checkForUpdates} />
        </div>
      )}
      {mode === "client_only" && <ServerUpdateSection />}
    </div>
  );
}
