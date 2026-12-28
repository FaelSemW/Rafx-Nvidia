<p align="center">
  <img src="docs/rafx-logo.png" alt="Rafx-Nvidia" width="220">
</p>

<h1 align="center">RAFx NVIDIA</h1>

<p align="center">
  <strong>Native Xbox Series X|S compatibility layer for Windows PCs (NVIDIA / Direct3D 12 Edition)</strong><br>
  Unified GUI Launcher · Full Hardware Ray Tracing &amp; Mesh Shaders · Zero Replacement Shaders · Unlocked Frame Rate
</p>

<p align="center">
  <a href="https://github.com/FaelSemW/Rafx-Nvidia/releases">Latest Releases</a> ·
  <a href="https://buymeacoffee.com/rafaelsemw">☕ Buy Me a Coffee</a> ·
  <a href="docs/asset-policy.md">Asset Policy</a> ·
  <a href="LICENSE">GPL-3.0 License</a>
</p>

---

> [!CAUTION]
> **STRICT COPYRIGHT &amp; ZERO-GAME-DATA POLICY — PLEASE READ**
>
> - **We do NOT provide, host, link, or distribute any game downloads, pirated copies, console dumps, keys, assets, or proprietary binaries.**
> - This repository contains **only open-source compatibility layer code, build/helper scripts, and documentation**.
> - No game executables, textures, shaders, audio, video, archives, or proprietary SDK DLLs are stored in this repository or its releases.
> - You must supply **your own legally owned and legally dumped copy** from your own Xbox console (`game_scarlett_master.exe` + game data, stored **outside** this repository). Requests for game downloads, dumps, or copyright circumvention will not be assisted. See [docs/asset-policy.md](docs/asset-policy.md).

---

## Support the Project

Developing, debugging, and optimizing an Xbox Series compatibility layer takes significant time and hardware testing. If RAFx NVIDIA helped you out and you would like to support ongoing updates (totally optional!):

☕ **Donate any amount on Buy Me a Coffee:** https://buymeacoffee.com/rafaelsemw

---

## How It Works

**RAFx does not emulate a console CPU.** Instead, the title's own **x86-64 code runs natively** on your Windows CPU while RAFx translates the Xbox Series system, memory, and GPU stack cleanly onto PC hardware:

```
Your own legal game dump (external folder)
   └─► rafx-loader ──► Maps game PE natively on x86-64 + applies safe runtime hooks
          │            (live frame rate / SimRate unlock, thread & memory fixes)
          ▼
       rafx-hle    ──► Implements Xbox Series OS / XDK / WinRT / XStore / GameInput APIs
          │            (Xbox 54+1 offline achievements, DualSense & M&K bindings, live F10 sync)
          ▼
       rafx-gpu    ──► Translates D3D12.X to host Direct3D 12 + Agility SDK
          │            (Hardware DXR 1.1+ Ray Tracing, Mesh Shaders, DLSS / FSR / XeSS)
          ▼
       rafx-shader ──► Translates RDNA2 console shader binaries directly to PC DXIL
                       (Cached content-addressed in %LOCALAPPDATA%\RafxNvidiaBenchmark\cache)
```

### Key Technical Highlights
- **Zero Replacement Shaders (`shader-replace` removed):** All rendering, compute, ray tracing, and post-processing run through the native RDNA2-to-DXIL translator with full workload integrity.
- **Honest Frame &amp; Integrity Architecture (G1–G5):** Unbounded pipeline waits without draw skipping, full RT BLAS/TLAS construction on DXR 1.1+ hardware without artificial triangle/instance drops, full `DispatchMesh` and `ExecuteIndirect` arguments, and pure observed frame accounting.
- **Unlocked Frame Rate + Safe Simulation Scaling:** Supports `30`, `40`, `60`, `75`, `90`, `120`, `144`, `240`, and `Uncapped` FPS with BLAKE3-verified title `Rate` and `SimRate` scaling so physics/world speed stay consistent above 60 FPS.
- **Multi-Vendor Upscaling + Clean Series S Path:** Defaults cleanly to the title's own path (`OWN` / AMD FidelityFX) when no external override is chosen—fixing blurry/broken Series S internal rendering—while supporting **NVIDIA DLSS / DLAA / Reflex / DLSS Frame Generation**, **AMD FidelityFX FSR**, and **Intel XeSS 3.0.2 (SR + FG)**. Official vendor SDK DLLs are fetched on demand into user data folders outside the repo.

---

## ⚠️ Required First Step: Enable NVIDIA Shader Heap (`2048 MB`)

Before playing, **you must configure the NVIDIA driver Shader Heap to `2048 MB`** (especially on RT + Mesh Shader workloads).

### Why `2048 MB` is mandatory
By default, the Windows NVIDIA driver caps per-application shader heaps at **512 MB** (`512 MiB`). Because Xbox Series titles under D3D12.X + RDNA2-to-DXIL translation allocate large shader/BVH descriptors and pipeline states, leaving the driver at `512 MB` frequently causes **`DXGI_ERROR_DEVICE_LOST` (`0x887A0005`)** crashes or **`DXGI_ERROR_DEVICE_HUNG` (`0x887A0006`)** hangs.

### How it works in RAFx
1. Open **`RAFx-NVIDIA-RT-Mesh-Experimental.exe`**.
2. On the **Home** screen under **Graphics Card**, check **Current driver heap**.
3. Click **`2048 MB`** *(you can also test `1024 MB` only if running strictly <= 10 GB VRAM without RT, but **`2048 MB`** is strongly recommended for stability)*.
4. Accept the **Windows Administrator (UAC) prompt once**.
5. What happens under the hood:
   - The launcher runs an elevated one-shot helper (`rafx.exe nv-profile --mb 2048`) that uses **NVAPI Driver Settings (`0x001A_BC0F`)** to add `rafx.exe` to its NVIDIA driver profile (`"rafx"`, or your existing custom profile) and set the shader heap to `2048 MiB` (`0x80000000`).
   - **You only need to do this once** per driver reinstall or executable path—the setting persists in your NVIDIA driver database and the game itself continues to run as a normal non-admin process.
   - Because the driver reads profiles at process startup, the change applies cleanly on the next game launch.

> [!NOTE]
> NVIDIA's driver shader cache and profile rules are tied to the executable path. Avoid moving `rafx.exe` across folders unnecessarily, or re-apply `2048 MB` once if you move it.

---

## Requirements

- **OS:** Windows 10 or Windows 11 (x64).
- **CPU:** x86-64 processor with **AVX2** support (`x86-64-v3`), 32 GB RAM recommended (or more for heavy open-world streaming).
- **GPU:** Direct3D 12 GPU with **Shader Model 6.6**, **Mesh Shaders**, and **DXR 1.1+ Hardware Ray Tracing** (built for NVIDIA GeForce RTX 20/30/40/50 series with an up-to-date driver; RTX 40/50 for DLSS Frame Generation with Hardware-Accelerated GPU Scheduling enabled).
- **Storage:** SSD recommended for streaming assets and shader cache.
- **Game Files:** Your own legal Xbox Series dump folder containing `game_scarlett_master.exe`, kept **outside** the repository.

---

## Quick Start Guide

1. **Download the launcher:** Grab the latest `RAFx-NVIDIA-RT-Mesh-Experimental.exe` from [GitHub Releases](https://github.com/FaelSemW/Rafx-Nvidia/releases).
2. **Select your game:** Open the launcher and click **Detect** or **Browse...** under **Game** to point to `game_scarlett_master.exe`.
3. **Set Shader Heap to `2048 MB`:** Under **Graphics Card**, click **`2048 MB`** and confirm the one-time UAC prompt.
4. **Pick your console & upscaler profile:**
   - **`Series X default` (Recommended for > 8 GB VRAM):** Native 1440p/4K options, automatic streaming budget, full Series X preset fidelity.
   - **`Series S` (For ~8 GB VRAM GPUs):** Set a safe **Stream budget** (`1800 MB` on 8 GB cards, `2500 MB` on 10–12 GB cards) to stay inside D3D12's local VRAM budget.
   - **Optional SDKs:** Under **Graphics Card**, download **FSR**, **DLSS**, or **XeSS 3.0.2** inside the launcher if needed (each downloads directly from official AMD/NVIDIA/Intel releases).
5. **Precompile Shaders (Recommended on first launch / new build / driver update):**
   - Go to the **Shaders** tab and click **Start precompilation**. This compiles pipelines ahead of time off-screen to drastically reduce in-game stutters.
6. **Click Play!**

---

## Features & In-Game Controls

| Key | Action |
|---|---|
| **`F9`** | Cycle in-game Performance HUD (`Off` → `Simple` → `Stats` → `Detailed`) |
| **`F10`** | Open/Close interactive **In-Game Settings Menu** (synced live with the Launcher's *In Game* tab) |
| **`F7`** | Toggle experimental **First-Person Camera** on foot and in vehicles |

### Additional Launcher Capabilities
- **14 UI Languages** with automatic detection (including English and Portuguese).
- **Unified Input Support:** Automatic live hot-switching between **Keyboard & Mouse**, **Xbox Controller**, and **PlayStation DualSense** (native HID adaptive triggers, haptics, dynamic lightbar, touchpad gestures).
- **Offline Achievements & Playtime Tracker:** Tracks all **54 Xbox Achievements + 100% Platinum** with Xbox-style animated pop-ups and chime audio, plus session/total playtime under **Info & Achievements**.
- **Saves Manager & Custom Keybindings:** Safe save backups/import and live rebinding via `bindings.ini` synchronized with `F10`.
- **Automatic GitHub Updater:** Checks for newer releases directly inside **Settings → Launcher**.

---

## Logs & Troubleshooting

All user configuration, unpacked runtime, cache, saves, and logs live outside the repository under:
- **Base folder:** `%LOCALAPPDATA%\RafxNvidiaBenchmark\`
- **Latest runtime log:** `%LOCALAPPDATA%\RafxNvidiaBenchmark\logs\play-nvidia-fire-v5.log`
- **Game config:** `%LOCALAPPDATA%\RafxNvidiaBenchmark\data\<TITLE_ID>\settings.ini`
- **Input bindings:** `%LOCALAPPDATA%\RafxNvidiaBenchmark\bindings.ini`

If you encounter crashes or visual issues:
- Make sure **Current driver heap** reads **`2048 MB`** on the launcher Home screen.
- On **8 GB VRAM** GPUs, use **Stream budget `1800`–`2250 MB`** and **Texture detail** appropriate for your VRAM.
- Clear and rebuild the shader cache from the **Shaders** tab after major GPU driver updates.
- When reporting a bug, attach your GPU/VRAM specs, Windows version, selected preset/upscaler, and `%LOCALAPPDATA%\RafxNvidiaBenchmark\logs\play-nvidia-fire-v5.log` (**never upload game files or copyrighted screenshots**).

---

## Building from Source

Prerequisites on Windows:
1. **Rust toolchain** matching [rust-toolchain.toml](rust-toolchain.toml) (via [rustup](https://rustup.rs)).
2. **Visual Studio 2022 / Build Tools** with *"Desktop development with C++"* (MSVC + Windows 10/11 SDK `dxc.exe` / `dxcompiler`).
3. Local optional runtime dependencies placed in `sdk/` (`sdk/D3D12` Agility SDK and `sdk/sdl/SDL3.dll`, excluded from Git).

Build, check, test, and package:

```powershell
# Lint & tests (no game data required)
cargo clippy --workspace --all-targets --locked
cargo test --workspace --locked

# Build release runtime + unified Windows launcher into dist\RAFx-NVIDIA-RT-Mesh-Experimental.exe
.\package.ps1
```

CLI direct usage (for automation / advanced users):

```powershell
.\target\release\rafx.exe nv-profile --mb 2048
.\target\release\rafx.exe precompile "D:\Games\MyDump\game_scarlett_master.exe" --console series-x
.\target\release\rafx.exe run "D:\Games\MyDump\game_scarlett_master.exe" --execute --console series-x
```

---

## Repository Structure

| Path | Description |
|---|---|
| `apps/rafx` | CLI front end (`run`, `precompile`, `nv-profile`, `translate`, `inspect`, `census`) |
| `apps/rafx-launcher` | Unified Win32/egui Kuromi-themed GUI launcher, auto-updater, SDK fetcher, save/achievement manager |
| `crates/rafx-loader` | PE preparation, native mapping, TLS/thread handling, and safe frame-rate/title hooks |
| `crates/rafx-hle` | Console OS API emulation, live `F10` menu/settings catalog, input, and offline achievements |
| `crates/rafx-gpu` | Direct3D 12.X → D3D12 runtime, DXR 1.1+ BVH/RT pipeline, DLSS/FSR/XeSS integration, `F9`/`F10` overlay |
| `crates/rafx-shader` | RDNA2 / GFX10 shader decoder, CFG/SSA optimizer, and PC DXIL emitter |
| `crates/rafx-formats` | Texture layouts, BCPack, and XMA/audio format decoders |
| `crates/rafx-game` | Build identities, SGD5 helpers, and console settings schemas |
| `crates/rafx-ultrawide` | Aspect-ratio & ultrawide viewport patches |
| `xtask` | Asset policy enforcement (`xtask/src/policy.rs`) and Git hook helpers |
| `docs` | Architecture notes, memory audits, troubleshooting, and [Asset Policy](docs/asset-policy.md) |

---

## License & Credits

- Licensed under the **GNU General Public License v3.0 or later** ([LICENSE](LICENSE)), except `crates/rafx-formats/src/bcpack-tables.bin` as noted in [docs/asset-policy.md](docs/asset-policy.md).
- Built upon upstream **Rafx / VIctory** (`skuza-oss/vodka` / `TrustNo1-Coder/Rafx`), with title frame-rate/large-page adaptations credited to `lewisdoesstuff/qfv` and all contributors listed in [CREDITS.md](CREDITS.md) and [ORIGEM.md](ORIGEM.md).
- Not affiliated with, endorsed by, or associated with Microsoft, NVIDIA, AMD, Intel, Sanrio, or any game developer or publisher.
