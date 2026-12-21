import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

/** Page-level title row: large heading, one-line subtitle, actions on the right. */
export function PageHeader({ title, subtitle, actions, className }: { title: ReactNode; subtitle?: ReactNode; actions?: ReactNode; className?: string }) {
  return (
    <header className={cn("mb-7 flex flex-wrap short:mb-5 items-end justify-between gap-x-6 gap-y-3", className)}>
      <div className="min-w-0">
        <h1 className="text-[34px] leading-[1.05] font-semibold text-ink short:text-[30px]">{title}</h1>
        {subtitle && <div className="mt-2 max-w-[72ch] text-[14px] text-muted">{subtitle}</div>}
      </div>
      {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
    </header>
  );
}

/** Centered error panel for a failed page load. */
export function LoadError({ message, retry }: { message: string; retry?: () => void }) {
  return (
    <div role="alert" className="surface mx-auto mt-16 max-w-md rounded-xl p-6 text-center">
      <p className="text-[14px] font-medium text-ink">Could not load this page</p>
      <p className="mt-1 text-[13px] text-muted">{message}</p>
      {retry && (
        <button type="button" onClick={retry} className="mt-4 text-[13px] font-medium text-fire hover:underline">
          Try again
        </button>
      )}
    </div>
  );
}
