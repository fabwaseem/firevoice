import { useLayoutEffect, useRef } from "react";

/** A log, shown at its end: the newest lines (what went wrong) are what the reader needs first. */
export function LogText({ text }: { text: string | null }) {
  const ref = useRef<HTMLPreElement>(null);
  useLayoutEffect(() => {
    if (ref.current) ref.current.scrollTop = ref.current.scrollHeight;
  }, [text]);
  return (
    <pre ref={ref} className="max-h-[60vh] overflow-auto rounded-md bg-surface-2 p-3 font-mono text-[11.5px] leading-relaxed text-ink-2 select-text">
      {text || "(empty)"}
    </pre>
  );
}
