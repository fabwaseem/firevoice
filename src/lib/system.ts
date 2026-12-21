/** This computer, as the desktop shell reads it natively (src-tauri/crates/firevoice-core): the hardware report and the
 * performance profile built from it. The types are generated from the Rust types (src/lib/bindings). */

import { inTauri } from "@/lib/backend";
import { invoke } from "@/lib/ipc";
import type { Device } from "@/lib/bindings/Device";
import type { CustomLimits } from "@/lib/bindings/CustomLimits";
import type { ProfileMode } from "@/lib/bindings/ProfileMode";
import type { SystemOverview } from "@/lib/bindings/SystemOverview";
import type { Tier } from "@/lib/bindings/Tier";

export type { SystemOverview } from "@/lib/bindings/SystemOverview";
export type { HardwareReport } from "@/lib/bindings/HardwareReport";
export type { Gpu } from "@/lib/bindings/Gpu";
export type { GpuVendor } from "@/lib/bindings/GpuVendor";
export type { GpuKind } from "@/lib/bindings/GpuKind";
export type { OsFamily } from "@/lib/bindings/OsFamily";
export type { Availability } from "@/lib/bindings/Availability";
export type { AccelBackend } from "@/lib/bindings/AccelBackend";
export type { Profile } from "@/lib/bindings/Profile";
export type { Tier } from "@/lib/bindings/Tier";
export type { Device } from "@/lib/bindings/Device";
export type { ProfileMode as Mode } from "@/lib/bindings/ProfileMode";
export type { CustomLimits } from "@/lib/bindings/CustomLimits";
export type { EngineLimits } from "@/lib/bindings/EngineLimits";

export async function systemOverview(refresh = false): Promise<SystemOverview | null> {
  if (!inTauri()) return null;
  return invoke<SystemOverview>("system_overview", { refresh });
}

/** Save the performance mode (and, for custom, the limits). The engines get it the next time they start. */
export async function performanceSet(mode: ProfileMode, custom?: CustomLimits): Promise<SystemOverview> {
  return invoke<SystemOverview>("performance_set", { mode, custom: custom ?? null });
}

export const MODES: { value: ProfileMode; label: string; hint: string }[] = [
  { value: "auto", label: "Automatic", hint: "What this computer supports." },
  { value: "low_resource", label: "Low resource", hint: "Half the processor and one engine at a time, so other programs stay quick." },
  { value: "balanced", label: "Balanced", hint: "Mid-sized limits, even on a strong computer." },
  { value: "performance", label: "Performance", hint: "Every core and the most memory, within what the hardware has." },
  { value: "custom", label: "Custom", hint: "Your own numbers, kept within what the hardware has." },
];

/** Sizes the way they are sold: 17.09e9 bytes -> "16 GB", 0.6 GB stays "0.6 GB" (same rule as profile::gb). */
export function fmtGb(bytes: number | null | undefined): string {
  if (bytes == null) return "unknown";
  const g = bytes / 2 ** 30;
  return Math.abs(g - Math.round(g)) < 0.15 ? `${Math.round(g)} GB` : `${g.toFixed(1)} GB`;
}

export const TIER_LABEL: Record<Tier, string> = { low: "Light", mid: "Balanced", high: "High-end" };
export const DEVICE_LABEL: Record<Device, string> = { cuda: "NVIDIA graphics card (CUDA)", mps: "Apple graphics (Metal)", cpu: "Processor" };
