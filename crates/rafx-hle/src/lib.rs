//! Our implementation of the Xbox system API surface.
//!
//! A title imports from three kinds of DLLs, and each gets its own policy:
//!
//! | kind | examples | handled by |
//! |------|----------|------------|
//! | Windows API sets the console shares with PC | `api-ms-win-core-synch-*`, `ws2_32.dll` | host pass-through, overridden here where console behaviour differs (paths, memory) |
//! | console-only system APIs | `xgameruntime.dll`, `xmem.dll`, `d3d12_xs.dll` | implemented here, in [`modules`] |
//! | anything else | | an unimplemented-import stub from the loader |
//!
//! Resolution order for every import: an implementation in [`modules`],
//! then the host if [`HostPolicy`] allows that DLL, then `Missing`.

pub mod achievements;
pub mod firstperson;
mod host;
pub mod modules;
pub mod mouselook;
pub mod native_actions;
pub mod population;
mod registry;
pub mod rainrange;
pub mod runtime;
pub mod settings;
pub mod stats;
pub mod vehicle;

pub use host::HostPolicy;
pub use registry::{HleExport, HleModule, registry};
pub use rafx_gpu::bvh;
pub use rafx_gpu::cardmem;
pub use rafx_gpu::cardzones;
pub use rafx_gpu::dlss;
pub use rafx_gpu::dlssfg;
pub use rafx_gpu::rr;
pub use rafx_gpu::ffx;
pub use rafx_gpu::fsr;
pub use rafx_gpu::xess;
pub use rafx_gpu::xefg;
pub use rafx_gpu::sharpen;
pub use rafx_gpu::console;
pub use rafx_gpu::copyback;
pub use rafx_gpu::descriptor::translate_as_host;
pub use rafx_gpu::reflex;
pub use rafx_gpu::nvprofile;
pub use modules::xmem::alias_pool_pages;
pub use rafx_gpu::title_wc_heap;
pub use rafx_gpu::wcdemand;
pub use rafx_gpu::descriptor::view_slot_freed;
pub use rafx_gpu::descriptor::view_slot_freeing;
pub use rafx_gpu::heapfeed;
pub use rafx_gpu::mips;
pub use rafx_gpu::slotfree;
#[cfg(feature = "diagnostics")]
pub use rafx_gpu::tableslots;
pub use rafx_gpu::rootsize;
pub use rafx_gpu::pager;
pub use rafx_gpu::pieces;
pub use rafx_gpu::streamed;
pub use rafx_gpu::tablefill;
pub use rafx_gpu::texevents;
pub use rafx_gpu::fence::wait_on_address;
pub use rafx_gpu::list::thin_drain;
pub use rafx_gpu::wcheap;

use rafx_loader::{ImportResolver, Provenance, Resolution};
use rafx_pe::ImportSymbol;

/// Resolves a title's imports against our runtime and the host.
#[derive(Debug, Default)]
pub struct HleResolver {
    pub host: HostPolicy,
}

impl HleResolver {
    pub fn new(host: HostPolicy) -> Self {
        HleResolver { host }
    }

    /// Where an import would come from, without binding anything.
    pub fn classify(&self, dll: &str, symbol: &ImportSymbol) -> Option<Provenance> {
        match self.resolve(dll, symbol) {
            Resolution::Found { provenance, .. } => Some(provenance),
            Resolution::Missing => None,
        }
    }
}

impl ImportResolver for HleResolver {
    fn resolve(&self, dll: &str, symbol: &ImportSymbol) -> Resolution {
        // Ordinal imports look up `#n`.
        if let Some(address) = registry::lookup(dll, &symbol.to_string()) {
            return Resolution::Found {
                address,
                provenance: Provenance::Hle,
            };
        }
        match self.host.resolve(dll, symbol) {
            Some(address) => Resolution::Found {
                address,
                provenance: Provenance::Host,
            },
            None => Resolution::Missing,
        }
    }
}
