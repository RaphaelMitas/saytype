import { useEffect, useState } from "react";

export function useSetting<T>(load: () => Promise<T>, save: (value: T) => Promise<void>) {
  const [value, setValue] = useState<T | null>(null);

  useEffect(() => {
    load().then(setValue).catch(console.error);
  }, [load]);

  const change = (next: T) => {
    setValue(next);
    save(next).catch(console.error);
  };

  return [value, change] as const;
}
