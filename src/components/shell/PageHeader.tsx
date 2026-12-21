import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

/** The page's title bar, the way a desktop app names its window: the name at reading size, what the page is for
 * beside it in a quieter voice, actions on the right. (A 34 px headline over a subtitle read as a web dashboard.)
 * The description drops under the name when the window is narrow. */
export function PageHeader({ title, subtitle, actions, className }: { title: ReactNode; subtitle?: ReactNode; actions?: ReactNode; className?: string }) {
  return (
    <header className={cn("mb-5 flex min-h-9 flex-wrap items-center justify-between gap-x-6 gap-y-2", className)}>
      <div className="flex min-w-0 flex-wrap items-baseline gap-x-3 gap-y-0.5">
        <h1 className="text-[19px] leading-tight font-semibold tracking-[-0.015em] text-ink">{title}</h1>
        {subtitle && <div className="min-w-0 max-w-[72ch] text-[13px] leading-snug text-muted">{subtitle}</div>}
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
