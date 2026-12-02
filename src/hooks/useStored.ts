import { useEffect, useRef, useState } from "react";
import { useTauriEvent } from "@/hooks/useTauriEvent";

export function useStored<T>(changed: string, fetch: () => Promise<T>) {
  const [value, setValue] = useState<T | null>(null);
  const [unreachable, setUnreachable] = useState<string | null>(null);
  const newest = useRef(0);

  const reload = () => {
    newest.current += 1;
    const request = newest.current;
    const ifNewest = (apply: () => void) => {
      if (request === newest.current) apply();
    };
    fetch()
      .then((fetched) =>
        ifNewest(() => {
          setValue(fetched);
          setUnreachable(null);
        }),
      )
      .catch((e) => ifNewest(() => setUnreachable(String(e))));
  };

  useTauriEvent(changed, reload);
  useEffect(reload, [fetch]);

  return { value, setValue, unreachable, reload };
}
