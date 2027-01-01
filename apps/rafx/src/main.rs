//! `rafx`: the command-line front end.
//!
//! Every command reads the user's own files and writes only to stdout or to
//! the user's cache directory (outside the repository).

mod agility;
mod census;
mod copyback;
mod cull_area;
mod guards;
mod heap_events;
mod hooks;
mod inspect;
mod mips;
mod mods;
mod photo_flash;
mod pieces;
mod run;
mod shader;
mod sites;
mod subrender;
mod translate;
mod weather;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};

/// The process's allocator: mimalloc v3 (3.3.2), whose per-thread heaps
/// keep the translation workers and the recording threads from queueing on
/// the system heap's locks. Only Rust's global allocator goes through
/// mimalloc; the title's CRT `malloc`, `XMemVirtualAlloc`, D3D12 and the
/// driver keep the system's heaps and `VirtualAlloc`.
#[cfg(not(feature = "diagnostics"))]
#[global_allocator]
static HEAP: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[cfg(feature = "diagnostics")]
#[global_allocator]
static HEAP: rafx_gpu::Counting<mimalloc::MiMalloc> = rafx_gpu::Counting(mimalloc::MiMalloc);

/// Sets `MIMALLOC_ALLOW_LARGE_OS_PAGES=1` before mimalloc's own TLS/CRT init so host
/// allocations use 2 MiB OS large pages when `SeLockMemoryPrivilege` is granted
/// (`RAFX_LARGE_PAGES`, on by default; `=0` off). Adapted from `lewisdoesstuff/qfv`
/// (`crates/victory-gpu/src/heap.rs`, GPL-3.0-or-later).
#[cfg(all(windows, not(test)))]
mod large_pages_early {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

    /// 0: callback did not run, 1: set variable, 2: disabled by RAFX_LARGE_PAGES=0,
    /// 3: MIMALLOC_ALLOW_LARGE_OS_PAGES already set by caller.
    pub(super) static DID: AtomicU8 = AtomicU8::new(0);

    const fn wide<const N: usize>(s: &str) -> [u16; N] {
        let bytes = s.as_bytes();
        let mut out = [0u16; N];
        let mut i = 0;
        while i < bytes.len() {
            out[i] = bytes[i] as u16;
            i += 1;
        }
        out
    }

    unsafe fn env_var(name: &[u16], buf: &mut [u16]) -> Option<usize> {
        use windows_sys::Win32::System::Environment::GetEnvironmentVariableW;
        let n = unsafe { GetEnvironmentVariableW(name.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
        if n == 0 { None } else { Some(n as usize) }
    }

    unsafe extern "system" fn at_start(_: *mut c_void, reason: u32, _: *mut c_void) {
        use windows_sys::Win32::System::Environment::SetEnvironmentVariableW;
        const DLL_PROCESS_ATTACH: u32 = 1;
        if reason != DLL_PROCESS_ATTACH {
            return;
        }
        const SWITCH: [u16; 17] = wide::<17>("RAFX_LARGE_PAGES");
        const MIMALLOC: [u16; 30] = wide::<30>("MIMALLOC_ALLOW_LARGE_OS_PAGES");
        const ONE: [u16; 2] = wide::<2>("1");
        let mut buf = [0u16; 8];
        if unsafe { env_var(&SWITCH, &mut buf) } == Some(1) && buf[0] == u16::from(b'0') {
            DID.store(2, Relaxed);
            return;
        }
        if unsafe { env_var(&MIMALLOC, &mut buf) }.is_some() {
            DID.store(3, Relaxed);
            return;
        }
        unsafe { SetEnvironmentVariableW(MIMALLOC.as_ptr(), ONE.as_ptr()) };
        DID.store(1, Relaxed);
    }

    #[used]
    #[unsafe(link_section = ".CRT$XLA1")]
    static AT_START: unsafe extern "system" fn(*mut c_void, u32, *mut c_void) = at_start;
}

#[cfg(windows)]
fn log_large_pages_line() {
    use windows_sys::Win32::System::Memory::GetLargePageMinimum;
    use windows_sys::Win32::System::ProcessStatus::{
        K32QueryWorkingSetEx, PSAPI_WORKING_SET_EX_INFORMATION,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    #[cfg(not(test))]
    let did = large_pages_early::DID.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    let did = 0u8;
    let asked = std::env::var_os("MIMALLOC_ALLOW_LARGE_OS_PAGES").is_some_and(|v| v != "0");
    let block = vec![1u8; 8 << 20];
    let mut info: PSAPI_WORKING_SET_EX_INFORMATION = unsafe { std::mem::zeroed() };
    info.VirtualAddress = block.as_ptr().cast_mut().cast();
    let queried = unsafe {
        K32QueryWorkingSetEx(
            GetCurrentProcess(),
            std::ptr::from_mut(&mut info).cast(),
            size_of::<PSAPI_WORKING_SET_EX_INFORMATION>() as u32,
        )
    } != 0;
    let landed = queried && (unsafe { info.VirtualAttributes.Flags } & (1 << 23)) != 0;
    let min_kb = unsafe { GetLargePageMinimum() } >> 10;
    tracing::info!(
        "large OS pages (RAFX_LARGE_PAGES, on by default; =0 off): {}; MIMALLOC_ALLOW_LARGE_OS_PAGES {}; fresh 8 MiB block {} in large pages (host minimum {} KiB)",
        match did {
            1 => "on, set at start",
            2 => "off by switch",
            3 => "variable pre-set",
            _ => "callback skipped",
        },
        if asked { "on" } else { "off" },
        if landed { "landed" } else { "did not land" },
        min_kb,
    );
    drop(block);
}

/// The build's identity (`build.rs` `build_id`), kept in the executable as
/// `RAFX-BUILD-ID:<id>;` for the release script to check and logged at start.
#[used]
static BUILD_ID: &str = concat!("RAFX-BUILD-ID:", env!("RAFX_BUILD_ID"), ";");

#[derive(Parser)]
#[command(
    name = "rafx",
    version,
    about = "RAFX — Run an Xbox Series title natively on Windows"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Summarise one PE image: headers, sections, imports, TLS, build id.
    Inspect {
        file: PathBuf,
        /// List every imported function.
        #[arg(long)]
        imports: bool,
        /// List every exported function.
        #[arg(long)]
        exports: bool,
    },
    /// Aggregate the imports of every PE image under the given paths and
    /// show which ones our runtime covers. Defaults to the game directory
    /// (`RAFX_GAME_DIR`).
    Census {
        paths: Vec<PathBuf>,
        /// Do not count host pass-through as covered.
        #[arg(long)]
        strict: bool,
        /// List every missing `dll!function`, most used first.
        #[arg(long)]
        missing: bool,
    },
    /// List the `dll!export` pairs an import library describes.
    LibExports {
        lib: PathBuf,
        /// List every export, not just per-DLL counts.
        #[arg(long)]
        list: bool,
    },
    /// Find shader containers in files or directories (also inside engine
    /// archives, if uncompressed) and report their layout.
    ShaderInfo {
        paths: Vec<PathBuf>,
        /// Print one line per container found.
        #[arg(long)]
        verbose: bool,
        /// Also list the decoded native instructions (implies --verbose).
        #[arg(long)]
        disasm: bool,
    },
    /// Run every shader found (containers, SGD5 files) through the
    /// translator and report what it cannot handle yet.
    Translate {
        paths: Vec<PathBuf>,
        /// Check emitted DXIL with dxil.dll's validator (`RAFX_DXIL`,
        /// else the newest Windows SDK's).
        #[arg(long)]
        validate: bool,
        /// Also create a host D3D12 pipeline for each emitted shader.
        #[arg(long)]
        pipelines: bool,
        /// Print one line per program and outcome.
        #[arg(long)]
        list: bool,
        /// Worker threads (default: every logical core; with --pipelines
        /// 3/4 of them, 2 to 24, fewer on low commit headroom).
        #[arg(long)]
        jobs: Option<usize>,
    },
    /// Pre-warm the gameplay disk shader cache (`RAFX_CACHE_DIR/shaders`)
    /// using the exact same host device limits and cache key as `rafx run`.
    PrepareShaders {
        paths: Vec<PathBuf>,
        /// Also warm host D3D12 pipelines for each translated shader.
        #[arg(long)]
        pipelines: bool,
        /// Worker threads (default: every logical core; with --pipelines
        /// 3/4 of them, 2 to 24, fewer on low commit headroom).
        #[arg(long)]
        jobs: Option<usize>,
    },
    /// Prepare, map and bind a title executable; with --execute, run it.
    Run {
        exe: PathBuf,
        /// What unimplemented imports do when called.
        #[arg(long, value_enum, default_value_t = Unimplemented::Trap)]
        unimplemented: Unimplemented,
        /// Disable host pass-through (everything must be implemented by us).
        #[arg(long)]
        strict: bool,
        /// Actually start the title. Without it, stop after binding.
        #[arg(long)]
        execute: bool,
        /// The console model the title sees (device type, memory).
        #[arg(long, value_enum, default_value_t = Console::SeriesX)]
        console: Console,
        /// Target in MB for lowering texture and geometry category budgets,
        /// relative to the console's streaming pool. The native total pool
        /// stays available for required loads. The title drops levels to fit
        /// the category targets.
        #[arg(long, value_name = "MB")]
        stream_budget: Option<u64>,
        /// The budget of the card's memory the layer goes by, in MB, in
        /// place of the system's where it is lower: for a card other
        /// programs share, or to run as a smaller card.
        #[arg(long, value_name = "MB")]
        card_budget: Option<u64>,
        /// Arguments for the title, after `--` (it reads the whole command
        /// line; a title that relaunches itself passes some).
        #[arg(last = true)]
        title_args: Vec<String>,
    },
    /// Show the paths the environment gives (`RAFX_GAME_DIR`,
    /// `RAFX_CACHE_DIR`, `RAFX_DATA_DIR`) and check them.
    Config,
    /// Warm the graphics pipeline cache.
    Precompile { exe: PathBuf, #[arg(long, value_enum, default_value = "series-s")] console: Console },
    /// Put NVIDIA's shader heap setting into this program's driver profile
    /// (`rafx-gpu` `nvprofile.rs`). Exit code 0 set, 1 failed, 2 needs
    /// administrator rights, 3 nothing to do here.
    Nvprofile,
    /// Query or set the NVIDIA shader heap.
    NvProfile { #[arg(long)] mb: Option<u32> },
}

#[derive(Clone, Copy, ValueEnum)]
enum Unimplemented {
    Trap,
    Zero,
}

#[derive(Clone, Copy, ValueEnum)]
enum Console {
    SeriesX,
    SeriesS,
}

fn main() -> Result<()> {
    rafx_core::logging::init();
    // Logs the whole marker so link-time optimisation cannot drop its text.
    tracing::info!(build = std::hint::black_box(BUILD_ID), "rafx build");
    #[cfg(windows)]
    log_large_pages_line();
    rafx_tracy::thread_name("rafx-main");
    rafx_tracy::wait_for_profiler();
    let cli = Cli::parse();
    match cli.command {
        Command::Inspect {
            file,
            imports,
            exports,
        } => inspect::run(&file, imports, exports),
        Command::Census {
            paths,
            strict,
            missing,
        } => census::run(paths, strict, missing),
        Command::LibExports { lib, list } => inspect::lib_exports(&lib, list),
        Command::ShaderInfo {
            paths,
            verbose,
            disasm,
        } => shader::run(paths, verbose || disasm, disasm),
        Command::Translate {
            paths,
            validate,
            pipelines,
            list,
            jobs,
        } => {
            // `RAFX_VIEW_LIMIT=<null slot>`: translate as on a host whose view heap is capped
            // there, with the end of the title's slots that follows from it.
            if let Some(n) = std::env::var("RAFX_VIEW_LIMIT").ok().and_then(|v| v.parse().ok()) {
                rafx_hle::translate_as_host(n);
            }
            translate::run(paths, validate, pipelines, list, jobs)
        }
        Command::PrepareShaders {
            paths,
            pipelines,
            jobs,
        } => translate::prepare_shaders(paths, pipelines, jobs),
        Command::Run {
            exe,
            unimplemented,
            strict,
            execute,
            console,
            stream_budget,
            card_budget,
            title_args,
        } => {
            // Mods load before the title is mapped and started, as RafxCity's do.
            if execute {
                mods::start_ultrawide(exe.parent());
                mods::load_mods();
            }
            run::run(&exe, unimplemented, strict, execute, console, stream_budget, card_budget, &title_args)
        }
        Command::Config => show_config(),
        Command::Precompile { exe, console } => {
            // SAFETY: set before the game and graphics threads are started.
            unsafe { std::env::set_var("RAFX_PRELOAD", "1") };
            run::run(&exe, Unimplemented::Trap, false, true, console, None, None, &[])
        }
        Command::NvProfile { mb } => std::process::exit(rafx_hle::nvprofile::heap_command(mb)),
        Command::Nvprofile => std::process::exit(rafx_hle::nvprofile::command()),
    }
}

fn show_config() -> Result<()> {
    let cfg = rafx_core::Config::load()?;
    let game = match &cfg.game_dir {
        Some(p) if p.exists() => format!("{}", p.display()),
        Some(p) => format!("{}  (does not exist)", p.display()),
        None => "(not set)".to_owned(),
    };
    println!("game_dir    : {game}");
    println!("cache_dir   : {}", cfg.cache_dir.display());
    println!("data_dir    : {}", cfg.data_dir.display());
    for p in cfg.game_dir.iter().chain([&cfg.cache_dir, &cfg.data_dir]) {
        if let Err(e) = rafx_core::ensure_outside_repo(p) {
            println!("POLICY VIOLATION: {e}");
        }
    }
    Ok(())
}

/// Paths given on the command line, or the game directory (`RAFX_GAME_DIR`).
pub(crate) fn default_paths(paths: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    if !paths.is_empty() {
        return Ok(paths);
    }
    let game = rafx_core::Config::load()?.game_dir;
    anyhow::ensure!(game.is_some(), "no paths given and RAFX_GAME_DIR is not set");
    Ok(game.into_iter().collect())
}
