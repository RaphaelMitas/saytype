import type { ReactNode } from "react";

interface PageHeaderProps {
  title: string;
  description: ReactNode;
  action?: ReactNode;
  error?: string | null;
}

export function PageHeader({ title, description, action, error }: PageHeaderProps) {
  return (
    <div className="flex items-start justify-between gap-2">
      <div>
        <h1 className="text-lg font-semibold">{title}</h1>
        <p className="text-sm text-muted-foreground">{description}</p>
        {error && <p className="mt-2 text-sm text-destructive">{error}</p>}
      </div>
      {action}
    </div>
  );
}
