"""Device-wide GPU memory. On Windows (WDDM) torch.cuda.mem_get_info() inside one process can report several GB more
free memory than the card really has (other processes' allocations are not fully visible), so decisions about
loading engines use nvidia-smi first and torch only as a fallback."""
from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
from typing import Optional

_TORCH_GPU: dict = {}


def torch_gpu() -> dict:
    """A GPU torch can use when nvidia-smi is not there: {name, vram_total_gb, vram_free_gb, hip} or {}.

    Importing torch costs seconds and ~500 MB that the server then keeps for good, so it is never done just to look:
    macOS has no CUDA (and nothing here measures Apple GPUs), and on Windows an NVIDIA driver always brings nvidia-smi,
    so the answer there is {} unless torch is loaded already anyway. Only Linux can have a torch built for AMD (ROCm)
    with no nvidia-smi; that is asked once, in a separate short-lived Python, and remembered."""
    if os.environ.get("FIREVOICE_ACCELERATOR", "").lower() == "cpu":
        return {}
    if "torch" in sys.modules:
        try:
            import torch
            if torch.cuda.is_available():
                free, total = torch.cuda.mem_get_info(0)
                return {"name": torch.cuda.get_device_name(0), "vram_total_gb": round(total / 1e9, 2),
                        "vram_free_gb": round(free / 1e9, 2), "hip": bool(getattr(torch.version, "hip", None))}
        except Exception:
            pass
        return {}
    if not sys.platform.startswith("linux"):
        return {}
    if "probe" not in _TORCH_GPU:
        probe = ("import json, torch\n"
                 "ok = torch.cuda.is_available()\n"
                 "print(json.dumps({'name': torch.cuda.get_device_name(0), 'vram_total_gb': round(torch.cuda.mem_get_info(0)[1] / 1e9, 2),"
                 " 'hip': bool(getattr(torch.version, 'hip', None))} if ok else {}))")
        found: dict = {}
        try:
            out = subprocess.run([sys.executable, "-c", probe], capture_output=True, text=True, timeout=60)
            if out.returncode == 0 and out.stdout.strip():
                found = json.loads(out.stdout.strip().splitlines()[-1])
        except Exception:
            pass
        _TORCH_GPU["probe"] = found
    return dict(_TORCH_GPU["probe"])


def free_vram_gb(index: int = 0) -> Optional[float]:
    smi = shutil.which("nvidia-smi")
    if smi:
        try:
            out = subprocess.run([smi, f"--id={index}", "--query-gpu=memory.free", "--format=csv,noheader,nounits"],
                                 capture_output=True, text=True, timeout=5)
            if out.returncode == 0 and out.stdout.strip():
                return float(out.stdout.strip().splitlines()[0]) / 1024.0
        except Exception:
            pass
    return torch_gpu().get("vram_free_gb") if "torch" in sys.modules else None


_GPU_CACHE: dict = {}


def gpu_info(index: int = 0) -> dict:
    """GPU name, memory and load. Read at most every 2 s: status bars ask often and nvidia-smi takes ~100 ms."""
    import time as _t
    hit = _GPU_CACHE.get(index)
    if hit and _t.monotonic() - hit[0] < 2.0:
        return dict(hit[1])
    info = _gpu_info(index)
    _GPU_CACHE[index] = (_t.monotonic(), info)
    return dict(info)


def _gpu_info(index: int = 0) -> dict:
    smi = shutil.which("nvidia-smi")
    if smi:
        try:
            out = subprocess.run([smi, f"--id={index}", "--query-gpu=name,memory.total,memory.used,memory.free,utilization.gpu,temperature.gpu",
                                  "--format=csv,noheader,nounits"], capture_output=True, text=True, timeout=5)
            if out.returncode == 0 and out.stdout.strip():
                name, total, used, free, util, temp = [x.strip() for x in out.stdout.strip().splitlines()[0].split(",")]
                return {"name": name, "vram_total_gb": round(float(total) / 1024, 2), "vram_used_gb": round(float(used) / 1024, 2),
                        "vram_free_gb": round(float(free) / 1024, 2), "utilization": int(float(util)), "temperature_c": int(float(temp))}
        except Exception:
            pass
    g = torch_gpu()
    return {k: v for k, v in g.items() if k != "hip"}
