import { useEffect, useRef, useState } from "react";
import { cn } from "@/lib/utils";
import { modKey } from "@/lib/platform";
import { toast } from "sonner";
import { inTauri } from "@/lib/backend";
import { invoke } from "@/lib/ipc";

type Item = { label: string; keys?: string; run: () => void | Promise<void>; disabled?: boolean };
type Open = { x: number; y: number; items: Item[] };

/** The right-click menu. The web view's own one offered Back, Refresh, Save as, Print and Inspect: browser things that
 * do nothing useful (or break the app) here. Instead: in a text box, Cut, Copy, Paste and Select all; over selected
 * text, Copy; anywhere else, no menu. In a development build, Shift+right-click still opens the web view's menu, for
 * Inspect. */
export function ContextMenu() {
  const [open, setOpen] = useState<Open | null>(null);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const onMenu = (e: MouseEvent) => {
      if (import.meta.env.DEV && e.shiftKey) return;
      e.preventDefault();
      const target = e.target as HTMLElement | null;
      const field = target?.closest<HTMLInputElement | HTMLTextAreaElement | HTMLElement>(
        'textarea, input:not([type=checkbox]):not([type=radio]):not([type=range]):not([type=button]):not([type=submit]):not([type=file]), [contenteditable=""], [contenteditable=true]',
      );
      const selected = window.getSelection()?.toString() ?? "";
      const items: Item[] = [];
      if (field) {
        const editable = !(field as HTMLInputElement).readOnly && !(field as HTMLInputElement).disabled;
        const hasSel =
          "selectionStart" in field && field.selectionStart !== null
            ? field.selectionStart !== field.selectionEnd
            : selected.length > 0;
        field.focus();
        items.push(
          { label: "Cut", keys: `${modKey}+X`, disabled: !editable || !hasSel, run: () => void document.execCommand("cut") },
          { label: "Copy", keys: `${modKey}+C`, disabled: !hasSel, run: () => void document.execCommand("copy") },
          {
            label: "Paste",
            keys: `${modKey}+V`,
            disabled: !editable,
            run: async () => {
              field.focus();
              try {
                // read by the app: the web view's own clipboard read pops a browser permission prompt
                const text = inTauri() ? await invoke<string>("clipboard_text") : await navigator.clipboard.readText();
                // insertText keeps the field's undo history and fires its input event, like typing it
                if (text && !document.execCommand("insertText", false, text)) throw new Error("not inserted");
              } catch {
                toast.message(`Press ${modKey}+V to paste`);
              }
            },
          },
          {
            label: "Select all",
            keys: `${modKey}+A`,
            run: () => {
              field.focus();
              if ("select" in field && typeof field.select === "function") field.select();
              else document.execCommand("selectAll");
            },
          },
        );
      } else if (selected.trim()) {
        items.push({ label: "Copy", keys: `${modKey}+C`, run: () => void navigator.clipboard.writeText(selected).catch(() => document.execCommand("copy")) });
      }
      setOpen(items.length ? { x: e.clientX, y: e.clientY, items } : null);
    };
    window.addEventListener("contextmenu", onMenu);
    return () => window.removeEventListener("contextmenu", onMenu);
  }, []);

  // closes on a click elsewhere, Escape, scrolling, resizing or leaving the window
  useEffect(() => {
    if (!open) return;
    const close = () => setOpen(null);
    const onDown = (e: PointerEvent) => {
      if (!ref.current?.contains(e.target as Node)) close();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
    };
    window.addEventListener("pointerdown", onDown, true);
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("scroll", close, true);
    window.addEventListener("resize", close);
    window.addEventListener("blur", close);
    ref.current?.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus({ preventScroll: true });
    return () => {
      window.removeEventListener("pointerdown", onDown, true);
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("scroll", close, true);
      window.removeEventListener("resize", close);
      window.removeEventListener("blur", close);
    };
  }, [open]);

  if (!open) return null;
  // kept inside the window near the edges
  const w = 220;
  const h = open.items.length * 32 + 10;
  const left = Math.min(open.x, window.innerWidth - w - 8);
  const top = open.y + h > window.innerHeight - 8 ? Math.max(8, open.y - h) : open.y;
  return (
    <div
      ref={ref}
      role="menu"
      className="surface-raised fixed z-[1000] rounded-xl p-1 text-[13px]"
      style={{ left, top, width: w }}
      onKeyDown={(e) => {
        const all = Array.from(ref.current?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? []);
        const at = all.indexOf(document.activeElement as HTMLButtonElement);
        if (e.key === "ArrowDown" || e.key === "ArrowUp") {
          e.preventDefault();
          all[(at + (e.key === "ArrowDown" ? 1 : -1) + all.length) % all.length]?.focus();
        }
      }}
    >
      {open.items.map((it) => (
        <button
          key={it.label}
          type="button"
          role="menuitem"
          disabled={it.disabled}
          // keep the text box's focus and selection: the action needs them
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            setOpen(null);
            void it.run();
          }}
          className={cn(
            "flex h-8 w-full items-center justify-between rounded-lg px-2.5 text-left text-ink outline-none",
            "hover:bg-surface-3 focus-visible:bg-surface-3 disabled:pointer-events-none disabled:text-faint",
          )}
        >
          {it.label}
          {it.keys && <span className="text-[12px] text-faint">{it.keys}</span>}
        </button>
      ))}
    </div>
  );
}
