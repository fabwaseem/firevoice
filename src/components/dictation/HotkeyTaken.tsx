import { AlertTriangle } from "@/components/icons";
import { Button } from "@/components/ui";
import { hotkeyLabels } from "@/lib/dictation";
import { cn } from "@/lib/utils";
import { useDictation, useDictationLive } from "@/stores/dictation";

/** Another program has the dictation keys: say so, and offer a combination that is free in one click. */
export function HotkeyTaken({ className }: { className?: string }) {
  const error = useDictationLive((s) => s.hotkeyError);
  const free = useDictationLive((s) => s.hotkeyFree);
  const set = useDictation((s) => s.set);
  if (!error) return null;
  return (
    <div role="alert" className={cn("flex flex-wrap items-center justify-between gap-2 rounded-md bg-warn-soft px-3 py-2 text-[12.5px] text-warn", className)}>
      <span className="flex min-w-0 items-center gap-2">
        <AlertTriangle className="size-4 shrink-0" /> {error}
      </span>
      {free && (
        <Button variant="outline" size="sm" onClick={() => set({ hotkey: free })}>
          Use {hotkeyLabels(free).join("+")}
        </Button>
      )}
    </div>
  );
}
