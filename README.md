<p align="center">
  <img src="docs/rafx-logo.png" alt="Rafx-Nvidia" width="220">
</p>

<h1 align="center">RAFx NVIDIA</h1>

<p align="center">
  <strong>Native Xbox Series X|S compatibility layer for Windows PCs (NVIDIA / Direct3D 12 Edition)</strong><br>
  Unified GUI Launcher · Hardware Ray Tracing &amp; Mesh Shaders · Pure RDNA2-to-DXIL Translation
</p>

<p align="center">
  <a href="https://github.com/FaelSemW/Rafx-Nvidia/releases">Latest Releases</a> ·
  <a href="https://buymeacoffee.com/rafaelsemw">☕ Buy Me a Coffee</a> ·
  <a href="docs/asset-policy.md">Asset Policy</a> ·
  <a href="#credits">Credits</a> ·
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
   └─► rafx-loader ──► Maps game PE natively on x86-64 + TLS & runtime setup
          ▼
       rafx-hle    ──► Implements Xbox Series OS / XDK / WinRT / XStore / GameInput APIs
          │            (Xbox 54+1 offline achievements, DualSense & M&K bindings, live F10 sync)
          ▼
       rafx-gpu    ──► Translates D3D12.X to host Direct3D 12 + Agility SDK
          │            (Hardware DXR 1.1+ Ray Tracing, Mesh Shaders, DLSS / FSR / XeSS)
          ▼
       rafx-shader ──► Translates RDNA2 console shader binaries directly to PC DXIL
                       (cached in %LOCALAPPDATA%\RafxNvidiaBenchmark\cache)
```

### Key Technical Highlights
- **Pure Native RDNA2-to-DXIL Translation:** Translates console RDNA2 graphics, compute, mesh, and inline `RayQuery` DXR 1.1 shaders directly to validated PC DXIL on the fly—featuring explicit buffer-address &amp; stride tracking (`ONLY_DATA`), straggler/selective-skip wave lowering, finite ray-interval guards, integer point-sampler rounding, and lock-free-safe shared descriptor-table serialization. Optional external `RAFX_SHADER_REPLACE` folders are **off by default** and refused up front if pointed at an empty directory.
- **Visual Fidelity &amp; Series S Parity:** Fixes Series S output-resolution highlight masks under `TAA2U` (`RAFX_FIX_HIGHLIGHT_MASKS`), restores lamp-profile `CUBE_ARRAYS` lowering, dispatches `CS_TemporalResolve2_Water` at full resolution, protects shoreline/pause HDR pool aliasing (`poolheap`), snapshots `CS_ResolveHairTables`, aligns `RR` camera view coordinates, and keeps the title's own upscaler (`OWN`) and `DEFAULT_LOOP_LIMIT = 0` by default under Meridian Gate v4 (`strict-parity`).
- **DXR 1.1+ Ray Tracing &amp; Synchronization Integrity:** Ensures RT synchronization initializes before descriptor heaps, adds UAV barriers after empty fallback TLAS writes, retires replaced BLAS/TLAS entries by GPU address, defers slab defragmentation swaps until GPU fence completion, maintains accurate per-frame RT telemetry (`tlas=`, `geom=`, `active_misses=`, `remap_active_miss=`, `lru_evicted=`), and records light DRED diagnostics automatically on the next launch after device loss (`RAFX_LOSS_DETAILS`).
- **CPU, Streaming &amp; Frame-Pacing Optimizations:** Schedules heavy parallel render phases first while preserving 2 FIFO lanes (`RAFX_TITLE_PHASE_ORDER`), caches inflated DirectStorage zlib blocks in RAM (`RAFX_DSTORAGE_INFLATE_CACHE`) with `RAFX_DSTORAGE_RING_FIFO` polled-status priority, and pre-warms changed buffer views during dark/loading screens (`RAFX_VIEWS_DARK` + `RAFX_DARK_CAP`) plus Windows 10 `0xC00` root-signature fallback resealing.
- **Flexible Frame-Rate Caps:** Supports `Default`, `30`, `40`, `60`, and `Uncapped` (`1000.0`) FPS targets synchronized with the title's display configuration and confirmed via settings readback logs.
- **Multi-Vendor Upscaling &amp; Opt-In Image Quality:** Preserves clean console-parity defaults out of the box, with opt-in tuning for **NVIDIA DLSS / DLAA / Reflex / DLSS Frame Generation**, **AMD FidelityFX FSR (with RCAS/CAS)**, and **Intel XeSS 3.0.2 (SR + FG)**—plus optional sharpness/clarity picks like `upscaler_mode = ultra_quality`, `upscaler_sharpener = rcas` (or `cas`), and `RAFX_SHADER_NAN_SCRUB=1`. Official vendor SDK DLLs are fetched on demand into user data folders outside the repo.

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
- **CPU:** x86-64 processor, 32 GB RAM recommended (or more for heavy open-world streaming).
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
   - **Optional SDKs &amp; Opt-In Image Quality:** Under **Graphics Card**, download **FSR**, **DLSS**, or **XeSS 3.0.2** inside the launcher if needed (each downloads directly from official AMD/NVIDIA/Intel releases). Defaults keep strict console parity; for crisper visuals on Series S when opting into an upscaler, set `upscaler_mode = ultra_quality` with `upscaler_sharpener = rcas` (in `settings.ini` or `F10`) and optionally set `RAFX_SHADER_NAN_SCRUB=1` to scrub non-finite pixel/UAV NaNs.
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
| `crates/rafx-loader` | PE preparation, native mapping, TLS and runtime setup |
| `crates/rafx-hle` | Console OS API emulation, live `F10` menu/settings catalog, input, and offline achievements |
| `crates/rafx-gpu` | Direct3D 12.X → D3D12 runtime, DXR 1.1+ BVH/RT pipeline, DLSS/FSR/XeSS integration, `F9`/`F10` overlay |
| `crates/rafx-shader` | RDNA2 / GFX10 shader decoder, CFG/SSA optimizer, and PC DXIL emitter |
| `crates/rafx-formats` | Texture layouts, BCPack, and XMA/audio format decoders |
| `crates/rafx-game` | Build identities, SGD5 helpers, and console settings schemas |
| `crates/rafx-ultrawide` | Aspect-ratio & ultrawide viewport patches |
| `xtask` | Asset policy enforcement (`xtask/src/policy.rs`) and Git hook helpers |
| `docs` | Architecture notes, memory audits, troubleshooting, and [Asset Policy](docs/asset-policy.md) |

---

## Credits

A tree of other people's work with a little on top; the history and upstream attributions are kept. See [ORIGEM.md](ORIGEM.md) and [CREDITS.md](CREDITS.md) for the full contributor list.

- **[foxhound](https://github.com/readmet3xt-lab/foxhound)** by **readmet3xt-lab** (`02fc18a`): Upstream base of this fork, and through it:
- **VIctory** by **Marvisak** and its contributors: the loader, the runtime services, the Direct3D 12 backend, and the shader recompiler.
- **fxceless/victory-fork**, **avatarmanz/VIctory-7900XTX**, **codec-d/cool_fox**, **DexNom/VIctory**, **Belobug/VIctory-Belobug-AMD**, and **myokex/victory-amd** (as named in [docs/README-nvidia.md](docs/README-nvidia.md)).
- **[skuza-oss/vodka](https://github.com/skuza-oss/vodka)** (`8c65543`): Upstream translation runtime lineage (see [ORIGEM.md](ORIGEM.md)).
- **[tyr0nsur/Darner](https://github.com/tyr0nsur/Darner)** (**TrustNo1**): Font outline prompts (`crates/rafx-game/src/prompts/font.rs`), HDR (`hdr.rs`, with **bandaid**), `mouselook.rs`, `menumouse.rs`, `callhook.rs`, `postfx.rs`, `watch.rs`, `live_outs.rs` (`Darner 33ceb0a`), and `med3` clamp lowering.
- **[sanzaru-js/Bedrock](https://github.com/sanzaru-js/Bedrock)** & **[lewisdoesstuff/qfv](https://github.com/lewisdoesstuff/qfv)**: Visual parity passes, Series S highlight masks, DXIL lowering, DirectStorage caching/scheduling, RT/pool synchronization, and stability fixes.
- **[lobomfz/VIctory-xmem](https://github.com/lobomfz/VIctory-xmem)** (`#273`) & **VIscosity**: DualSense adaptive triggers, actuator haptics (`crates/rafx-hle/src/modules/gameinput/haptics.rs`), and HID support.
- **larp-more-better** (`v0.8.1`): 16-bit depth-stencil bias scaling (`crates/rafx-gpu/src/pipeline/host/d16_bias.rs`) and discard-zero barrier handling (`barriers/discards.rs`).
- **LarpCity** (`larpcity/larp` / `gamingwithhomie/larp`, historically referenced in some imported source comments as `RafxCity` / `gamingwithhomie69/rafxcity`), **PengVIn** (`0.3.2` by **joshdude**), **[outcome/VI-Ultrawide](https://github.com/outcome/VI-Ultrawide)** (`v0.1.9`, MIT), **[MrEikka/jaxe](https://github.com/MrEikka/jaxe)** (`xefg`), **sov87** (`larp-weather-fix`), **Nerr** (`larp-nerr`), **aqu1nex**, **PandaChanMan**, **PoolBoyVI**, **Aspect12**, **DKSus17/Suspect**, **ka1qux/clancy-larp**, **Tequila**, **LinkoArts**, **longroad**, **DILIH**, **Leslie-d-a/VIctory-NVIDIA-HWRT**, **dakisback2/VIctory-Nvidia-Linux**, and **VODKA**.
- Everyone who sent pull requests to this lineage: named individually in [CREDITS.md](CREDITS.md).
- Testing save sharing (`EXPORT SAVE` / `IMPORT SAVE`) with their own saves: [DueTonight](https://github.com/DueTonight) and [mikan123pro](https://github.com/mikan123pro).
- Third-party work inside the source, each credited in the file that uses it:
  - **FFmpeg** (LGPL-2.1-or-later, used under GPL-3.0-or-later): the XMA2 frame decoder follows `wmaprodec.c`, and its tables are converted from `wmaprodata.h` (`crates/rafx-formats/src/xma.rs`, `crates/rafx-formats/src/xma/tables.rs`).
  - **Mesa** (MIT; opcode names Copyright (c) 2018 Valve Corporation) and **AMD addrlib** (MIT): GFX10 opcode names and texture address layouts (`crates/rafx-shader/src/gfx10/opcodes.rs`, `crates/rafx-formats/src/texture.rs`).
  - **XCL** ([github.com/ivall/xcl](https://github.com/ivall/xcl)): historically referenced upstream for console-only CPU instruction behavior (`crates/rafx-loader/src/console_insn.rs`; see [docs/README-nvidia.md](docs/README-nvidia.md)).
- NVIDIA Streamline / DLSS / Reflex, AMD FidelityFX SDK, and Intel XeSS DLLs are third-party vendor binaries loaded at run time outside the repository.
- Significant portions of the upstream and fork codebase were written with [Claude Code](https://claude.com/claude-code).

## License

GPL-3.0-or-later, as **Darner** and **foxhound**. See [LICENSE](LICENSE); third-party source notices stay with their files and assets remain governed by [docs/asset-policy.md](docs/asset-policy.md).
