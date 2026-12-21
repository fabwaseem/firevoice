import { useCallback, useEffect, useState } from "react";
import { AlertTriangle, Cpu, HardDrive, Monitor, RefreshCw, Zap } from "@/components/icons";
import { Badge, Button, Card, CardBody, CardHeader, Label, Skeleton } from "@/components/ui";
import { DEVICE_LABEL, TIER_LABEL, fmtGb, systemOverview, type AccelBackend, type SystemOverview } from "@/lib/system";
import { inTauri } from "@/lib/backend";

const ACCEL: { key: keyof SystemOverview["hardware"]["acceleration"]; label: string }[] = [
  { key: "cuda", label: "CUDA" },
  { key: "metal", label: "Metal" },
  { key: "rocm", label: "ROCm" },
  { key: "vulkan", label: "Vulkan" },
  { key: "directml", label: "DirectML" },
];

function Row({ icon, title, children }: { icon: React.ReactNode; title: string; children: React.ReactNode }) {
  return (
    <div className="flex gap-3">
      <div className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg bg-surface-3 text-muted [&>svg]:size-4">{icon}</div>
      <div className="min-w-0 flex-1">
        <div className="text-[11px] font-semibold tracking-[0.08em] text-muted uppercase">{title}</div>
        <div className="mt-0.5 text-[13px] text-ink">{children}</div>
      </div>
    </div>
  );
}

function AccelBadge({ label, b }: { label: string; b: AccelBackend }) {
  const tone = b.state === "available" ? "ok" : b.state === "unknown" ? "neutral" : "neutral";
  return (
    <Badge tone={tone} dot={b.state === "available"} title={b.detail} className={b.state === "available" ? "" : "opacity-60"}>
      {label}
      {b.version ? ` ${b.version}` : ""}
    </Badge>
  );
}

/** What FireVoice sees of this computer and how it will use it (read natively by the desktop shell). */
export function SystemSection() {
  const [data, setData] = useState<SystemOverview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async (refresh: boolean) => {
    setBusy(true);
    try {
      setData(await systemOverview(refresh));
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }, []);

  useEffect(() => {
    void load(false);
  }, [load]);

  if (!inTauri()) return null;

  const action = (
    <Button size="sm" variant="ghost" onClick={() => load(true)} disabled={busy} aria-label="Read the hardware again">
      <RefreshCw className={busy ? "size-3.5 animate-spin" : "size-3.5"} />
      Refresh
    </Button>
  );

  if (error) {
    return (
      <Card>
        <CardHeader title="This computer" action={action} />
        <CardBody>
          <p className="text-[13px] text-bad">{error}</p>
        </CardBody>
      </Card>
    );
  }

  if (!data) {
    return (
      <Card>
        <CardHeader title="This computer" />
        <CardBody className="space-y-3">
          <Skeleton className="h-5 w-2/3" />
          <Skeleton className="h-5 w-1/2" />
          <Skeleton className="h-5 w-3/5" />
        </CardBody>
      </Card>
    );
  }

  const { hardware: hw, profile: p } = data;
  const gpus = hw.gpus.filter((g) => g.kind !== "virtual");
  const cores = hw.cpu.physical_cores ? `${hw.cpu.physical_cores} cores, ${hw.cpu.logical_cores} threads` : `${hw.cpu.logical_cores} threads`;
  const attention = [...p.warnings, ...p.unused, ...hw.notes];

  return (
    <Card>
      <CardHeader
        title="This computer"
        description="What FireVoice found on this computer, read directly from the system, and the profile it suggests for it."
        action={action}
      />
      <CardBody className="space-y-5">
        <div className="rounded-xl border border-line bg-surface-2 p-4">
          <div className="flex flex-wrap items-center gap-2">
            <Badge tone={p.tier === "high" ? "fire" : p.tier === "mid" ? "info" : "neutral"}>{TIER_LABEL[p.tier]}</Badge>
            <span className="text-[13px] font-medium text-ink">Runs on: {p.gpu ?? DEVICE_LABEL[p.device]}</span>
          </div>
          <ul className="mt-2 space-y-1">
            {p.reasons.map((r) => (
              <li key={r} className="text-[13px] text-ink-2">
                {r}
              </li>
            ))}
          </ul>
          <p className="mt-2 text-[12px] text-muted tabular">
            {p.limits.cpu_threads} processor threads · {p.limits.vram_budget_bytes != null ? `${fmtGb(p.limits.vram_budget_bytes)} of graphics memory · ` : ""}
            up to {p.limits.parallel_workers} {p.limits.parallel_workers === 1 ? "copy" : "copies"} of an engine at once
          </p>
        </div>

        {attention.length > 0 && (
          <ul className="space-y-1.5">
            {attention.map((w) => (
              <li key={w} className="flex gap-2 text-[13px] text-ink-2">
                <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-warn" />
                <span>{w}</span>
              </li>
            ))}
          </ul>
        )}

        <div className="grid gap-4 sm:grid-cols-2">
          <Row icon={<Cpu />} title="Processor">
            <div>{hw.cpu.brand}</div>
            <div className="text-[12px] text-muted">
              {cores} · {fmtGb(hw.memory.total_bytes)} memory ({fmtGb(hw.memory.available_bytes)} free)
            </div>
          </Row>
          <Row icon={<Monitor />} title="System">
            <div>{hw.os.name}</div>
            <div className="text-[12px] text-muted">{hw.os.arch === "aarch64" ? "ARM 64-bit" : hw.os.arch === "x86_64" ? "64-bit" : hw.os.arch}</div>
          </Row>
          <Row icon={<Zap />} title={gpus.length === 1 ? "Graphics" : "Graphics adapters"}>
            {gpus.length === 0 && <div className="text-muted">None found</div>}
            {gpus.map((g) => (
              <div key={g.name} className="mb-1 last:mb-0">
                <div>{g.name}</div>
                <div className="text-[12px] text-muted">
                  {g.kind === "unified"
                    ? "Shares the system memory"
                    : g.kind === "integrated"
                      ? "Built into the processor"
                      : g.vram_total_bytes != null
                        ? `${fmtGb(g.vram_total_bytes)} of its own memory${g.vram_free_bytes != null ? `, ${fmtGb(g.vram_free_bytes)} free` : ""}`
                        : "Memory not reported"}
                  {g.driver_version ? ` · driver ${g.driver_version}` : ""}
                </div>
              </div>
            ))}
          </Row>
          <Row icon={<HardDrive />} title="Storage">
            {hw.volumes
              .filter((v) => !v.removable)
              .map((v) => (
                <div key={v.mount} className="text-[13px]">
                  {v.mount} <span className="text-muted">· {fmtGb(v.available_bytes)} free of {fmtGb(v.total_bytes)}{v.kind !== "unknown" ? ` · ${v.kind.toUpperCase()}` : ""}</span>
                </div>
              ))}
          </Row>
        </div>

        <div>
          <Label hint="hover for details">Acceleration found</Label>
          <div className="flex flex-wrap gap-1.5">
            {ACCEL.map(({ key, label }) => (
              <AccelBadge key={key} label={label} b={hw.acceleration[key]} />
            ))}
          </div>
          <p className="mt-2 text-[12px] text-muted">
            Found on this computer is not the same as used: today the voice engines run on NVIDIA cards through CUDA, or on the processor.
          </p>
        </div>
      </CardBody>
    </Card>
  );
}
