import type { HTMLAttributes, KeyboardEvent, ReactNode } from "react";
import { cn } from "@/lib/utils";

type Tone = "neutral" | "fire" | "ok" | "warn" | "bad" | "info";

const tones: Record<Tone, string> = {
  neutral: "bg-surface-3 text-ink-2",
  fire: "bg-fire-soft text-fire",
  ok: "bg-ok-soft text-ok",
  warn: "bg-warn-soft text-warn",
  bad: "bg-bad-soft text-bad",
  info: "bg-info-soft text-info",
};

/** Arrow keys, Home and End move between the options of a radio group and pick the one they land on, as radio groups
 * do everywhere else. Put it on the element with role="radiogroup". */
export function radioKeys(e: KeyboardEvent<HTMLElement>) {
  const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
  if (step === undefined && e.key !== "Home" && e.key !== "End") return;
  const radios = Array.from(e.currentTarget.querySelectorAll<HTMLElement>('[role="radio"]')).filter(
    (r) => !r.hasAttribute("disabled") && r.getAttribute("aria-disabled") !== "true",
  );
  if (!radios.length) return;
  const at = radios.indexOf(document.activeElement as HTMLElement);
  const next = e.key === "Home" ? 0 : e.key === "End" ? radios.length - 1 : (Math.max(at, 0) + (step ?? 0) + radios.length) % radios.length;
  e.preventDefault();
  radios[next].focus();
  radios[next].click();
}

export function Badge({ tone = "neutral", className, dot, children, ...rest }: HTMLAttributes<HTMLSpanElement> & { tone?: Tone; dot?: boolean }) {
  return (
    <span
      className={cn("inline-flex h-[22px] items-center gap-1.5 rounded-full px-2 text-[11.5px] font-medium whitespace-nowrap", tones[tone], className)}
      {...rest}
    >
      {dot && <span className="size-1.5 rounded-full bg-current" aria-hidden />}
      {children}
    </span>
  );
}

/** Selectable pill used for filters and style pickers. */
export function Chip({
  active,
  className,
  children,
  ...rest
}: React.ButtonHTMLAttributes<HTMLButtonElement> & { active?: boolean }) {
  return (
    <button
      type="button"
      aria-pressed={active}
      className={cn(
        "inline-flex h-8 shrink-0 items-center gap-1.5 rounded-full border px-3 text-[13px] font-medium whitespace-nowrap transition-[background,border,color,transform] active:scale-[0.97]",
        active ? "border-transparent bg-ink text-bg" : "border-line bg-surface text-ink-2 hover:border-line-strong hover:text-ink",
        className,
      )}
      {...rest}
    >
      {children}
    </button>
  );
}

export function Segmented<T extends string>({
  value,
  onChange,
  options,
  className,
  size = "md",
  ariaLabel,
}: {
  value: T;
  onChange: (v: T) => void;
  options: { value: T; label: ReactNode; icon?: ReactNode }[];
  className?: string;
  size?: "sm" | "md";
  ariaLabel?: string;
}) {
  return (
    <div role="radiogroup" aria-label={ariaLabel} onKeyDown={radioKeys} className={cn("inline-flex items-center gap-0.5 rounded-md bg-surface-3 p-0.5", className)}>
      {options.map((o) => {
        const on = o.value === value;
        return (
          <button
            key={o.value}
            type="button"
            role="radio"
            aria-checked={on}
            onClick={() => onChange(o.value)}
            className={cn(
              "inline-flex items-center gap-1.5 rounded-sm font-medium whitespace-nowrap transition-[background,color,box-shadow]",
              size === "sm" ? "h-7 px-2.5 text-[12.5px]" : "h-8 px-3 text-[13px]",
              on ? "bg-surface text-ink shadow-[var(--edge),0_1px_2px_rgba(0,0,0,0.12)]" : "text-muted hover:text-ink",
            )}
          >
            {o.icon}
            {o.label}
          </button>
        );
      })}
    </div>
  );
}

export function Skeleton({ className }: { className?: string }) {
  return <div className={cn("skeleton rounded-md", className)} aria-hidden />;
}

export function EmptyState({
  icon,
  title,
  description,
  action,
  className,
}: {
  icon?: ReactNode;
  title: ReactNode;
  description?: ReactNode;
  action?: ReactNode;
  className?: string;
}) {
  return (
    <div role="status" className={cn("flex flex-col items-center justify-center px-6 py-14 text-center", className)}>
      {icon && <div className="mb-4 flex size-12 items-center justify-center rounded-2xl bg-surface-3 text-muted [&>svg]:size-6">{icon}</div>}
      <h3 className="text-[15px] font-semibold text-ink">{title}</h3>
      {description && <p className="mt-1 max-w-sm text-[13px] text-muted">{description}</p>}
      {action && <div className="mt-5">{action}</div>}
    </div>
  );
}

export function Kbd({ children }: { children: ReactNode }) {
  return <kbd className="rounded-[5px] border border-line bg-surface-2 px-1.5 py-0.5 font-sans text-[11px] text-muted">{children}</kbd>;
}

/** Four animated bars indicating audio activity. */
export function Equalizer({ className, active = true }: { className?: string; active?: boolean }) {
  return (
    <span className={cn("inline-flex h-3.5 items-end gap-[2px]", className)} aria-hidden>
      {[0, 1, 2, 3].map((i) => (
        <span key={i} className={cn("w-[3px] rounded-full bg-current", active ? "eq-bar h-full" : "h-[35%]")} />
      ))}
    </span>
  );
}

export function ProgressBar({ value, className, tone = "fire", label = "Progress" }: { value: number; className?: string; tone?: "fire" | "ok" | "info"; label?: string }) {
  const w = Math.max(0, Math.min(100, value * 100));
  const color = { fire: "fire-gradient", ok: "bg-ok", info: "bg-info" }[tone];
  return (
    <div className={cn("h-1.5 w-full overflow-hidden rounded-full bg-surface-3", className)} role="progressbar" aria-label={label} aria-valuenow={Math.round(w)} aria-valuemin={0} aria-valuemax={100}>
      <div className={cn("h-full rounded-full transition-[width] duration-300", color)} style={{ width: `${w}%` }} />
    </div>
  );
}

/** Generated artwork tile for a voice / render, deterministic from a seed string. */
export function ArtTile({ seed, className, children, image }: { seed: string; className?: string; children?: ReactNode; image?: string | null }) {
  if (image) {
    // a voice avatar: the image fills the tile; children (e.g. a playing indicator) sit on a soft shade above it
    return (
      <div className={cn("relative flex items-center justify-center overflow-hidden rounded-lg bg-surface-3 text-white", className)} aria-hidden>
        <img src={image} alt="" loading="lazy" draggable={false} className="absolute inset-0 size-full object-cover" />
        {children ? <span className="relative z-10 flex size-full items-center justify-center bg-black/35">{children}</span> : null}
      </div>
    );
  }
  // the brand's own range, red-orange to amber, so tiles sit with the voice portraits instead of a rainbow;
  // the seed only moves the hue a little and the light's angle
  let h = 0;
  for (let i = 0; i < seed.length; i++) h = (h * 31 + seed.charCodeAt(i)) >>> 0;
  const hue = 6 + (h % 30);
  const angle = 120 + (h % 70);
  return (
    <div
      className={cn("relative flex items-center justify-center overflow-hidden rounded-lg text-white shadow-[inset_0_1px_0_rgba(255,255,255,0.2)]", className)}
      style={{
        background: `linear-gradient(${angle}deg, hsl(${hue + 8} 92% 62%), hsl(${hue} 82% 46%))`,
      }}
      aria-hidden
    >
      {children}
    </div>
  );
}

/** Why the action beside it cannot run yet, in one short line ("Choose a recording first."). Shown instead of leaving
 * a greyed-out button to explain itself; announced politely when it changes. */
export function ActionHint({ children, className }: { children?: ReactNode; className?: string }) {
  if (!children) return null;
  return (
    <p role="status" className={cn("text-[12.5px] text-faint", className)}>
      {children}
    </p>
  );
}

/** A list or panel that could not load, inside a card: what failed and a way to try again (not an empty state, which
 * would say there is nothing there). */
export function InlineError({ what, retry, className }: { what: string; retry?: () => void; className?: string }) {
  return (
    <div role="alert" className={cn("flex flex-wrap items-center justify-between gap-3 rounded-lg bg-bad-soft px-3 py-2.5 text-[13px] text-bad", className)}>
      <span>Could not load {what}. Check that FireVoice is running.</span>
      {retry && (
        <button type="button" onClick={retry} className="rounded-md px-2 py-1 font-medium underline-offset-2 hover:underline focus-visible:ring-2 focus-visible:ring-bad/40">
          Try again
        </button>
      )}
    </div>
  );
}
