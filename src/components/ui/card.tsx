import type { HTMLAttributes, ReactNode } from "react";
import { cn } from "@/lib/utils";

export function Card({ className, raised, ...rest }: HTMLAttributes<HTMLDivElement> & { raised?: boolean }) {
  return <div className={cn(raised ? "surface-raised" : "surface", "rounded-xl", className)} {...rest} />;
}

export function CardHeader({
  title,
  description,
  action,
  className,
}: {
  title: ReactNode;
  description?: ReactNode;
  action?: ReactNode;
  className?: string;
}) {
  return (
    <div className={cn("flex items-start justify-between gap-4 px-5 pt-4 pb-3", className)}>
      <div className="min-w-0">
        <h2 className="text-[15px] font-semibold tracking-[-0.005em] text-ink">{title}</h2>
        {description && <p className="mt-0.5 text-[13px] text-muted">{description}</p>}
      </div>
      {action && <div className="shrink-0">{action}</div>}
    </div>
  );
}

export function CardBody({ className, ...rest }: HTMLAttributes<HTMLDivElement>) {
  return <div className={cn("px-5 pb-5", className)} {...rest} />;
}

/** The name of a group of controls, in sentence case: it names the thing, it does not shout. */
export function Label({ className, children, htmlFor, hint, icon }: { className?: string; children: ReactNode; htmlFor?: string; hint?: ReactNode; icon?: ReactNode }) {
  return (
    <div className={cn("mb-1.5 flex items-baseline justify-between gap-3", className)}>
      <label htmlFor={htmlFor} className="inline-flex items-center gap-1.5 text-[12.5px] font-medium text-muted [&>svg]:size-3.5 [&>svg]:shrink-0 [&>svg]:text-faint">
        {icon}
        {children}
      </label>
      {hint && <span className="text-[12px] text-faint tabular">{hint}</span>}
    </div>
  );
}
