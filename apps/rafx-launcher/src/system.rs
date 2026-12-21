//! What this PC is: processor, memory, graphics card and Windows version,
//! read from the registry and the running system.

use std::path::Path;

pub struct GpuInfo {
    pub name: String,
    /// Dedicated memory in MiB, when the driver reports it.
    pub vram_mb: u64,
}

/// Who made the card: the launcher shows the settings each one needs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Vendor {
    Nvidia,
    Amd,
    Intel,
    Other,
}

impl Vendor {
    pub fn from_name(name: &str) -> Vendor {
        let name = name.to_ascii_lowercase();
        if name.contains("nvidia") || name.contains("geforce") || name.contains("quadro") || name.contains("rtx") || name.contains("gtx") {
            Vendor::Nvidia
        } else if name.contains("amd") || name.contains("radeon") || name.contains("ati ") {
            Vendor::Amd
        } else if name.contains("intel") || name.contains("arc") || name.contains("iris") || name.contains("uhd") {
            Vendor::Intel
        } else {
            Vendor::Other
        }
    }

    pub fn label(self, lang: crate::settings::Language) -> &'static str {
        match self {
            Vendor::Nvidia => "NVIDIA",
            Vendor::Amd => "AMD",
            Vendor::Intel => "Intel",
            Vendor::Other => crate::i18n::tr(lang, "Outra", "Other"),
        }
    }
}

pub struct SystemInfo {
    pub cpu: String,
    pub threads: usize,
    pub ram_mb: u64,
    pub gpus: Vec<GpuInfo>,
    pub os: String,
}

impl SystemInfo {
    pub fn gpu(&self) -> Option<&GpuInfo> {
        self.gpus.iter().max_by_key(|g| g.vram_mb)
    }

    pub fn vram_mb(&self) -> u64 {
        self.gpu().map_or(0, |g| g.vram_mb)
    }

    /// The maker of the card the launcher configures.
    pub fn vendor(&self) -> Vendor {
        self.gpu().map_or(Vendor::Other, |g| Vendor::from_name(&g.name))
    }
}

pub fn detect() -> SystemInfo {
    SystemInfo {
        cpu: cpu_name(),
        threads: std::thread::available_parallelism().map_or(0, |n| n.get()),
        ram_mb: total_ram_mb(),
        gpus: gpus(),
        os: os_name(),
    }
}

fn cpu_name() -> String {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
        .and_then(|key| key.get_value::<String, _>("ProcessorNameString"))
        .map(|s| s.trim().to_owned())
        .unwrap_or_default()
}

fn os_name() -> String {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    let key = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    match key {
        Ok(key) => {
            let product: String = key.get_value("ProductName").unwrap_or_else(|_| "Windows".to_owned());
            let version: String = key.get_value("DisplayVersion").unwrap_or_default();
            let build: String = key.get_value("CurrentBuild").unwrap_or_default();
            format!("{product} {version} ({build})").trim().replace("  ", " ")
        }
        Err(_) => "Windows".to_owned(),
    }
}

fn total_ram_mb() -> u64 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `status` is a live, correctly sized MEMORYSTATUSEX.
    if unsafe { GlobalMemoryStatusEx(&mut status) }.is_ok() {
        status.ullTotalPhys / (1024 * 1024)
    } else {
        0
    }
}

fn gpus() -> Vec<GpuInfo> {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    let mut found = Vec::new();
    let Ok(class) = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}")
    else {
        return found;
    };
    for name in class.enum_keys().flatten() {
        if !name.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Ok(key) = class.open_subkey(&name) else { continue };
        let Ok(desc) = key.get_value::<String, _>("DriverDesc") else { continue };
        let vram = key
            .get_value::<u64, _>("HardwareInformation.qwMemorySize")
            .map(|bytes| bytes / (1024 * 1024))
            .or_else(|_| key.get_value::<u32, _>("HardwareInformation.MemorySize").map(|bytes| bytes as u64 / (1024 * 1024)))
            .unwrap_or(0);
        found.push(GpuInfo { name: desc, vram_mb: vram });
    }
    found.sort_by_key(|g| std::cmp::Reverse(g.vram_mb));
    found.dedup_by(|a, b| a.name == b.name);
    found
}

/// Whether `path` is a title executable the launcher knows.
pub fn is_game_exe(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("game_scarlett_master.exe"))
}
