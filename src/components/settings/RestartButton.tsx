import { useState } from "react";
import { Button } from "@/components/ui/button";

export function RestartButton({
  label,
  restart,
  onError,
}: {
  label: string;
  restart: () => Promise<void>;
  onError: (error: unknown) => void;
}) {
  const [restarting, setRestarting] = useState(false);

  const click = () => {
    setRestarting(true);
    restart().catch((error) => {
      onError(error);
      setRestarting(false);
    });
  };

  return (
    <Button size="sm" disabled={restarting} onClick={click}>
      {restarting ? "Restarting…" : label}
    </Button>
  );
}
