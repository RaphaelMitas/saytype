import { useEffect, useState } from "react";
import { useTauriEvent } from "@/hooks/useTauriEvent";

export function useStored<T>(changed: string, fetch: () => Promise<T>) {
  const [value, setValue] = useState<T | null>(null);
  const [unreachable, setUnreachable] = useState<string | null>(null);

  const reload = () => {
    fetch()
      .then((fetched) => {
        setValue(fetched);
        setUnreachable(null);
      })
      .catch((e) => setUnreachable(String(e)));
  };

  useTauriEvent(changed, reload);
  useEffect(reload, [fetch]);

  return { value, setValue, unreachable, reload };
}
