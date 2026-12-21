/** This computer, as the desktop shell reads it natively (src-tauri/crates/firevoice-core): the hardware report and the
 * performance profile built from it. Mirrors the Rust types in hardware/mod.rs and profile.rs. */

import { inTauri } from "@/lib/backend";

export type OsFamily = "windows" | "linux" | "macos" | "other";
export type GpuVendor = "nvidia" | "amd" | "intel" | "apple" | "microsoft" | "other";
export type GpuKind = "discrete" | "integrated" | "unified" | "virtual" | "unknown";
export type Availability = "available" | "unavailable" | "unknown";

export interface Gpu {
  name: string;
  vendor: GpuVendor;
  kind: GpuKind;
  vram_total_bytes: number | null;
  vram_free_bytes: number | null;
  shared_bytes: number | null;
  driver_version: string | null;
  d3d12: boolean | null;
  sources: string[];
}

export interface AccelBackend {
  state: Availability;
  version: string | null;
  detail: string;
}

export interface HardwareReport {
  schema: number;
  os: { family: OsFamily; name: string; version: string | null; kernel: string | null; arch: string };
  cpu: { brand: string; vendor: string; arch: string; physical_cores: number | null; logical_cores: number; features: string[] };
  memory: { total_bytes: number; available_bytes: number };
  gpus: Gpu[];
  acceleration: { cuda: AccelBackend; rocm: AccelBackend; metal: AccelBackend; vulkan: AccelBackend; directml: AccelBackend };
  volumes: { mount: string; total_bytes: number; available_bytes: number; kind: "ssd" | "hdd" | "unknown"; removable: boolean }[];
  notes: string[];
}

export type Tier = "low" | "mid" | "high";
export type Device = "cuda" | "mps" | "cpu";
export type Mode = "auto" | "low_resource" | "balanced" | "performance" | "custom";

export interface Profile {
  mode: Mode;
  tier: Tier;
  hardware_tier: Tier;
  device: Device;
  gpu: string | null;
  limits: {
    cpu_threads: number;
    vram_budget_bytes: number | null;
    ram_budget_bytes: number;
    parallel_workers: number;
    prefer_quantized: boolean;
    torch_build: "cuda" | "cpu" | "standard";
  };
  reasons: string[];
  unused: string[];
  warnings: string[];
}

export interface SystemOverview {
  hardware: HardwareReport;
  profile: Profile;
}

export async function systemOverview(refresh = false): Promise<SystemOverview | null> {
  if (!inTauri()) return null;
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<SystemOverview>("system_overview", { refresh });
}

/** Sizes the way they are sold: 17.09e9 bytes -> "16 GB", 0.6 GB stays "0.6 GB" (same rule as profile::gb). */
export function fmtGb(bytes: number | null | undefined): string {
  if (bytes == null) return "unknown";
  const g = bytes / 2 ** 30;
  return Math.abs(g - Math.round(g)) < 0.15 ? `${Math.round(g)} GB` : `${g.toFixed(1)} GB`;
}

export const TIER_LABEL: Record<Tier, string> = { low: "Light", mid: "Balanced", high: "High-end" };
export const DEVICE_LABEL: Record<Device, string> = { cuda: "NVIDIA graphics card (CUDA)", mps: "Apple graphics (Metal)", cpu: "Processor" };
