import { useLayoutEffect, useRef, useState, type ReactNode } from "react";

type Notify = (near: boolean) => void;
const watchers = new WeakMap<Element, { io: IntersectionObserver; notify: Map<Element, Notify> }>();

/** One observer per scrolling area, however many rows it has. */
function watch(el: Element, notify: Notify): () => void {
  const root = el.closest("main") ?? document.documentElement;
  let w = watchers.get(root);
  if (!w) {
    const calls = new Map<Element, Notify>();
    w = {
      notify: calls,
      io: new IntersectionObserver((es) => es.forEach((e) => calls.get(e.target)?.(e.isIntersecting)), {
        root: root === document.documentElement ? null : root,
        rootMargin: "900px 0px",
      }),
    };
    watchers.set(root, w);
  }
  const { io, notify: calls } = w;
  calls.set(el, notify);
  io.observe(el);
  return () => {
    calls.delete(el);
    io.unobserve(el);
  };
}

/** A row of a very long list: drawn only while it is near the visible part, an empty box of its height otherwise.
 * A row being typed in stays drawn wherever the page is scrolled. */
export function Near({ height, className, children }: { height: number; className?: string; children: () => ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  const [near, setNear] = useState(false);
  const last = useRef(height);
  useLayoutEffect(() => {
    const el = ref.current!;
    return watch(el, (v) => {
      if (!v) {
        if (el.contains(document.activeElement)) return;
        last.current = el.offsetHeight || last.current;
      }
      setNear(v);
    });
  }, []);
  return (
    <div ref={ref} className={className} style={near ? undefined : { height: last.current }}>
      {near && children()}
    </div>
  );
}
