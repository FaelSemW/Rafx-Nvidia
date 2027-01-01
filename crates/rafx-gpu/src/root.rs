//! Root signatures.
//!
//! Serializing goes to the host's `D3D12SerializeRootSignature` (or its
//! versioned form): the description is laid out as on PC, and the blob it
//! returns works as the console's, whose two methods sit in the same slots.
//! The console's own flags (bit 24 and up) are dropped first.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

mod digest;

use std::ffi::{CStr, c_void};
use std::sync::OnceLock;

use crate::object::{
    self, E_INVALIDARG, E_NOTIMPL, HRESULT, Iid, Object, ROOT_SIGNATURE, Table, This, guid,
};
use crate::resource::PAGEABLE_IIDS;

const ROOT_SIGNATURE_IIDS: [Iid; 3] = [
    guid(
        0xc54a6b66,
        0x72df,
        0x4ee8,
        [0x8b, 0xe5, 0xa9, 0x46, 0xa1, 0x42, 0x92, 0x14],
    ),
    PAGEABLE_IIDS[1],
    PAGEABLE_IIDS[2],
];

const CONSOLE_FLAGS: u32 = 0xff00_0000;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Desc {
    parameter_count: u32,
    parameters: *const c_void,
    sampler_count: u32,
    samplers: *const c_void,
    flags: u32,
}

/// Every version's description starts with the fields of [`Desc`].
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VersionedDesc {
    version: u32,
    desc: Desc,
}

type Serialize =
    unsafe extern "system" fn(*const Desc, u32, *mut *mut c_void, *mut *mut c_void) -> HRESULT;
type SerializeVersioned =
    unsafe extern "system" fn(*const VersionedDesc, *mut *mut c_void, *mut *mut c_void) -> HRESULT;

/// An export of the host's `d3d12.dll` in System32, looked up once.
fn host_export(cache: &OnceLock<Option<usize>>, name: &CStr) -> Option<usize> {
    *cache.get_or_init(|| {
        use windows_sys::Win32::System::LibraryLoader::{
            GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
        };
        let dll: Vec<u16> = "d3d12.dll".encode_utf16().chain([0]).collect();
        // SAFETY: a NUL-terminated name; System32 only.
        let module = unsafe {
            LoadLibraryExW(
                dll.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if module.is_null() {
            return None;
        }
        // SAFETY: a loaded module and a NUL-terminated name.
        unsafe { GetProcAddress(module, name.as_ptr().cast()) }.map(|f| f as usize)
    })
}

/// Root signature flags refused by Windows 10 `d3d12.dll` (`E_INVALIDARG`),
/// stripped on retry and written back with a resealed DXBC digest (QFV `f6cb602`):
/// `CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED` (0x400) | `SAMPLER_HEAP_DIRECTLY_INDEXED` (0x800).
const NEWER_HOST_FLAGS: u32 = 0xc00;

/// Writes `flags` into the `RTS0` part of `blob` (`ID3DBlob`: pointer at slot 3,
/// size at slot 4) and updates the container digest so the deserializer accepts it.
fn restore_flags(blob: *mut c_void, flags: u32) {
    if blob.is_null() || flags == 0 {
        return;
    }
    // SAFETY: valid `ID3DBlob` returned by the host serializer.
    let (data, size) = unsafe {
        let table = *blob.cast::<*const usize>();
        let pointer: unsafe extern "system" fn(*mut c_void) -> *mut u8 =
            std::mem::transmute(*table.add(3));
        let length: unsafe extern "system" fn(*mut c_void) -> usize =
            std::mem::transmute(*table.add(4));
        (pointer(blob), length(blob))
    };
    if data.is_null() || size < 32 {
        return;
    }
    // SAFETY: exclusive ownership of the newly serialized blob's buffer.
    let bytes = unsafe { std::slice::from_raw_parts_mut(data, size) };
    let word = |b: &[u8], at: usize| -> Option<usize> {
        Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize)
    };
    if &bytes[0..4] != b"DXBC" {
        return;
    }
    let Some(count) = word(bytes, 28) else {
        return;
    };
    for i in 0..count {
        let Some(at) = word(bytes, 32 + 4 * i) else {
            return;
        };
        if bytes.get(at..at + 4) == Some(b"RTS0") {
            let field = at + 8 + 20;
            if let Some(old) = word(bytes, field) {
                bytes[field..field + 4].copy_from_slice(&((old as u32) | flags).to_le_bytes());
                digest::seal(bytes);
                static TOLD: std::sync::atomic::AtomicBool =
                    std::sync::atomic::AtomicBool::new(false);
                if !TOLD.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    tracing::info!(
                        flags = format_args!("{flags:#x}"),
                        "root signatures: stripped unsupported flags on retry and sealed blob"
                    );
                }
            }
            return;
        }
    }
}

/// Calls a host root-signature serializer and retries without [`NEWER_HOST_FLAGS`]
/// if the host rejects them (`E_INVALIDARG` on older Windows 10 `d3d12.dll`).
unsafe fn serialize_with_fallback(
    flags: u32,
    blob: *mut *mut c_void,
    error: *mut *mut c_void,
    mut call: impl FnMut(u32) -> HRESULT,
) -> HRESULT {
    let mut result = call(flags);
    let kept = flags & NEWER_HOST_FLAGS;
    if result < 0 && kept != 0 {
        if !error.is_null() {
            // SAFETY: caller-provided error out-pointer populated by the failed call.
            let prev = unsafe { *error };
            if !prev.is_null() {
                // SAFETY: `IUnknown::Release` on slot 2 of the error `ID3DBlob`.
                unsafe {
                    let table = *prev.cast::<*const usize>();
                    let rel: unsafe extern "system" fn(*mut c_void) -> u32 =
                        std::mem::transmute(*table.add(2));
                    rel(prev);
                    *error = std::ptr::null_mut();
                }
            }
        }
        result = call(flags & !NEWER_HOST_FLAGS);
        if result >= 0 && !blob.is_null() {
            // SAFETY: host wrote `*blob` on success.
            restore_flags(unsafe { *blob }, kept);
        }
    }
    result
}

fn without_console_flags(desc: Desc) -> Desc {
    if desc.flags & CONSOLE_FLAGS != 0 {
        tracing::debug!(
            flags = format_args!("{:#x}", desc.flags),
            "root signature: the console's flags dropped"
        );
    }
    Desc {
        flags: desc.flags & !CONSOLE_FLAGS,
        ..desc
    }
}

/// `d3d12_xs!D3D12SerializeRootSignature`.
pub extern "system" fn serialize(
    desc: *const Desc,
    version: u32,
    blob: *mut *mut c_void,
    error: *mut *mut c_void,
) -> HRESULT {
    // SAFETY: the title passes a description (null is tolerated).
    let Some(&desc) = (unsafe { desc.as_ref() }) else {
        return E_INVALIDARG;
    };
    static FUNCTION: OnceLock<Option<usize>> = OnceLock::new();
    let Some(address) = host_export(&FUNCTION, c"D3D12SerializeRootSignature") else {
        tracing::warn!("root signatures: no host d3d12.dll to serialize them");
        return E_NOTIMPL;
    };
    let host = without_console_flags(desc);
    // SAFETY: the export has this signature; it takes what the title passed.
    unsafe {
        let f = std::mem::transmute::<usize, Serialize>(address);
        serialize_with_fallback(host.flags, blob, error, |flags| {
            let d = Desc { flags, ..host };
            f(&d, version, blob, error)
        })
    }
}

/// `d3d12_xs!D3D12SerializeVersionedRootSignature`.
pub extern "system" fn serialize_versioned(
    desc: *const VersionedDesc,
    blob: *mut *mut c_void,
    error: *mut *mut c_void,
) -> HRESULT {
    // SAFETY: the title passes a description (null is tolerated).
    let Some(&desc) = (unsafe { desc.as_ref() }) else {
        return E_INVALIDARG;
    };
    static FUNCTION: OnceLock<Option<usize>> = OnceLock::new();
    let Some(address) = host_export(&FUNCTION, c"D3D12SerializeVersionedRootSignature") else {
        tracing::warn!("root signatures: no host d3d12.dll to serialize them");
        return E_NOTIMPL;
    };
    let host = without_console_flags(desc.desc);
    // SAFETY: the export has this signature; it takes what the title passed.
    unsafe {
        let f = std::mem::transmute::<usize, SerializeVersioned>(address);
        serialize_with_fallback(host.flags, blob, error, |flags| {
            let d = VersionedDesc {
                desc: Desc { flags, ..host },
                ..desc
            };
            f(&d, blob, error)
        })
    }
}

type Deserialize =
    unsafe extern "system" fn(*const u8, usize, *const Iid, *mut *mut c_void) -> HRESULT;

/// `d3d12_xs!D3D12CreateRootSignatureDeserializer`: our blobs are the
/// host's serialization, so the host's deserializer reads them, and its
/// object (IUnknown, then the description getter) is laid out as the
/// console's. The title's upscaler asks with the PC interface id.
pub extern "system" fn create_deserializer(
    blob: *const u8,
    size: usize,
    iid: *const Iid,
    out: *mut *mut c_void,
) -> HRESULT {
    if blob.is_null() || out.is_null() {
        return E_INVALIDARG;
    }
    static FUNCTION: OnceLock<Option<usize>> = OnceLock::new();
    let Some(address) = host_export(&FUNCTION, c"D3D12CreateRootSignatureDeserializer") else {
        tracing::warn!("root signatures: no host d3d12.dll to deserialize them");
        return E_NOTIMPL;
    };
    // SAFETY: the export has this signature; it takes what the title passed.
    unsafe { std::mem::transmute::<usize, Deserialize>(address)(blob, size, iid, out) }
}

#[repr(C)]
struct RootSignature {
    object: Object,
    /// The serialized form, kept for translating pipelines later.
    blob: Vec<u8>,
}

/// Device method.
pub(crate) extern "system" fn create(
    _: This,
    _nodes: u32,
    blob: *const u8,
    size: usize,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    if blob.is_null() || size == 0 {
        return E_INVALIDARG;
    }
    // SAFETY: the title passes `size` bytes.
    let blob = unsafe { std::slice::from_raw_parts(blob, size) }.to_vec();
    tracing::debug!(size, "root signature: created");
    let root = Box::new(RootSignature {
        object: Object::new(&FUNCTIONS),
        blob,
    });
    object::hand_out(ROOT_SIGNATURE, root, iid, &ROOT_SIGNATURE_IIDS, out)
}

extern "system" fn query(this: This, iid: *const Iid, out: *mut This) -> HRESULT {
    let found = object::is(iid, &ROOT_SIGNATURE_IIDS).then_some(this);
    object::answer(ROOT_SIGNATURE, iid, found, out)
}
extern "system" fn release(this: This) -> u32 {
    object::release_boxed::<RootSignature>(this)
}

/// IUnknown 3, object 4, device child 1.
static FUNCTIONS: Table<24> = {
    let mut f = object::d3d12_object(object::missing_table::<ROOT_SIGNATURE, 24>());
    f[0] = query as *const ();
    f[2] = release as *const ();
    f[7] = object::parent_device as *const (); // 0x38
    Table(f)
};

#[cfg(all(windows, test))]
mod tests {
    use super::*;
    use crate::object::S_OK;

    #[test]
    fn restored_flag_blobs_seal_and_deserialize() {
        use windows::Win32::Graphics::Direct3D12::ID3D12RootSignatureDeserializer;
        use windows::core::Interface;

        let take = |blob: *mut c_void| -> Vec<u8> {
            // SAFETY: valid `ID3DBlob` released at the end of this closure.
            unsafe {
                let table = *blob.cast::<*const usize>();
                let ptr: unsafe extern "system" fn(*mut c_void) -> *const u8 =
                    std::mem::transmute(*table.add(3));
                let len: unsafe extern "system" fn(*mut c_void) -> usize =
                    std::mem::transmute(*table.add(4));
                let rel: unsafe extern "system" fn(*mut c_void) -> u32 =
                    std::mem::transmute(*table.add(2));
                let bytes = std::slice::from_raw_parts(ptr(blob), len(blob)).to_vec();
                rel(blob);
                bytes
            }
        };
        let iid = ID3D12RootSignatureDeserializer::IID;
        let iid = guid(iid.data1, iid.data2, iid.data3, iid.data4);
        let deserialize = |bytes: &[u8]| {
            let mut out = std::ptr::null_mut();
            let made = create_deserializer(bytes.as_ptr(), bytes.len(), &iid, &mut out);
            if made == S_OK {
                // SAFETY: host handed out this interface; drop to release.
                drop(unsafe { ID3D12RootSignatureDeserializer::from_raw(out.cast()) });
            }
            made
        };
        let parameters: [[u32; 8]; 7] = std::array::from_fn(|i| [1, 0, i as u32, 0, 1, 0, 0, 0]);
        for count in 0..=7 {
            let base = Desc {
                parameter_count: count,
                parameters: parameters.as_ptr().cast(),
                sampler_count: 0,
                samplers: std::ptr::null(),
                flags: 0x1,
            };
            let (mut blob, mut error) = (std::ptr::null_mut(), std::ptr::null_mut());
            assert_eq!(serialize(&base, 1, &mut blob, &mut error), S_OK);
            restore_flags(blob, NEWER_HOST_FLAGS);
            let mut restored = take(blob);
            let mut sealed = restored.clone();
            digest::seal(&mut sealed);
            assert_eq!(restored, sealed, "count={count}");
            assert_eq!(deserialize(&restored), S_OK, "count={count}");
            restored[4] ^= 1;
            assert_eq!(deserialize(&restored), E_INVALIDARG, "count={count}");
        }
    }
}
