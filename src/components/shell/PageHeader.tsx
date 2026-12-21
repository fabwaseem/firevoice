import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

/** The top of a page: what it is for, in one quiet line, with its actions on the right. No visible title: the
 * sidebar already shows where you are, and a headline made the app read as a web dashboard. The title stays for
 * screen readers (the page's h1). */
export function PageHeader({ title, subtitle, actions, className }: { title: ReactNode; subtitle?: ReactNode; actions?: ReactNode; className?: string }) {
  if (!subtitle && !actions) return <h1 className="sr-only">{title}</h1>;
  return (
    <header className={cn("mb-4 flex min-h-9 flex-wrap items-center justify-between gap-x-6 gap-y-2", className)}>
      <h1 className="sr-only">{title}</h1>
      {subtitle ? <div className="min-w-0 max-w-[72ch] text-[13px] leading-snug text-muted">{subtitle}</div> : <span />}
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
