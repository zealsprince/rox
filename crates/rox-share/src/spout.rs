//! Spout2, spoken directly on Direct3D 11 and Win32, with the layout and names of
//! leadedge/Spout2 at 2bd42d21 (BSD 2-clause).
//!
//! Every map here can be made by any program in the session first and at any size, and every
//! lock can be held by one. So a map is read only as far as its committed view goes, a lock is
//! tried once with a zero timeout and the work skipped when it's held, and a stranger's texture
//! is opened only on the receiver's own device. The info map's size and format are never
//! trusted: the opened texture's description is.

use std::ffi::{CString, c_void};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HMODULE, INVALID_HANDLE_VALUE,
    WAIT_ABANDONED, WAIT_OBJECT_0,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_10_0,
    D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
    ID3D11DeviceContext,
};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory1};
use windows::Win32::System::Memory::{
    CreateFileMappingA, FILE_MAP_ALL_ACCESS, FILE_MAP_READ, MEM_COMMIT, MEMORY_BASIC_INFORMATION,
    MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingA, PAGE_READWRITE, UnmapViewOfFile,
    VirtualQuery,
};
use windows::Win32::System::Threading::{CreateMutexA, ReleaseMutex, WaitForSingleObject};
use windows::core::{Interface as _, PCSTR};

use crate::Error;

mod directory;
mod receive;
mod send;

pub(crate) use directory::Directory;
pub(crate) use receive::Receiver;
pub(crate) use send::Sender;

pub(crate) const AVAILABLE: bool = true;

pub(crate) fn own_app() -> String {
    String::new()
}

pub(crate) const LISTS_OWN: bool = true;

const NAME_LEN: usize = 256;
const MAX_SENDERS: usize = 64;
const INFO_LEN: usize = 280;

const LIST: &str = "SpoutSenderNames";
const ACTIVE: &str = "ActiveSenderName";

pub(crate) fn platform(what: &str, err: impl std::fmt::Display) -> Error {
    Error::Platform(format!("{what}: {err}"))
}

fn cstr(name: &str) -> Result<CString, Error> {
    CString::new(name).map_err(|_| Error::BadName)
}

/// A named mutex, created if no one has yet. Spout pairs one with each map and the texture.
pub(crate) struct Mutex(HANDLE);

impl Mutex {
    pub(crate) fn named(name: &str) -> Result<Self, Error> {
        let name = cstr(name)?;
        // SAFETY: a NUL-terminated name that outlives the call.
        let handle = unsafe { CreateMutexA(None, false, PCSTR(name.as_ptr() as _)) }
            .map_err(|e| platform("CreateMutex", e))?;
        Ok(Self(handle))
    }

    /// Tried once. An abandoned mutex is ours now, which is what a holder that died leaves.
    pub(crate) fn try_lock(&self) -> Option<Locked<'_>> {
        // SAFETY: a live handle and a zero timeout.
        let got = unsafe { WaitForSingleObject(self.0, 0) };
        (got == WAIT_OBJECT_0 || got == WAIT_ABANDONED).then_some(Locked(self))
    }
}

impl Drop for Mutex {
    fn drop(&mut self) {
        // SAFETY: ours to close.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub(crate) struct Locked<'a>(&'a Mutex);

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        // SAFETY: this thread took it in `try_lock`.
        unsafe {
            let _ = ReleaseMutex(self.0.0);
        }
    }
}

/// A named file mapping, viewed only as far as its committed pages go, and the mutex Spout
/// pairs with it, "<name>_mutex".
pub(crate) struct Map {
    handle: HANDLE,
    view: *mut u8,
    len: usize,
    pub(crate) mutex: Mutex,
    /// False when the name was already taken and this is someone else's map.
    pub(crate) made: bool,
}

// SAFETY: the view is only read and written through `read` and `write`, which copy.
unsafe impl Send for Map {}

impl Map {
    pub(crate) fn create(name: &str, size: usize) -> Result<Self, Error> {
        let n = cstr(name)?;
        // SAFETY: a NUL-terminated name, the paging file and a plain size.
        let handle = unsafe {
            CreateFileMappingA(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                0,
                size as u32,
                PCSTR(n.as_ptr() as _),
            )
        }
        .map_err(|e| platform("CreateFileMapping", e))?;
        // SAFETY: read straight after the call that set it.
        let made = unsafe { GetLastError() } != ERROR_ALREADY_EXISTS;
        Self::view(name, handle, true, made)
    }

    /// None when no map of that name exists.
    pub(crate) fn open(name: &str, write: bool) -> Option<Self> {
        let n = cstr(name).ok()?;
        let access = if write {
            FILE_MAP_ALL_ACCESS
        } else {
            FILE_MAP_READ
        };
        // SAFETY: a NUL-terminated name.
        let handle = unsafe { OpenFileMappingA(access.0, false, PCSTR(n.as_ptr() as _)) }.ok()?;
        Self::view(name, handle, write, false).ok()
    }

    fn view(name: &str, handle: HANDLE, write: bool, made: bool) -> Result<Self, Error> {
        let access = if write {
            FILE_MAP_ALL_ACCESS
        } else {
            FILE_MAP_READ
        };
        // SAFETY: a live mapping handle; the whole section is viewed.
        let view = unsafe { MapViewOfFile(handle, access, 0, 0, 0) };
        if view.Value.is_null() {
            // SAFETY: ours to close.
            unsafe {
                let _ = CloseHandle(handle);
            }
            return Err(Error::Platform(format!("MapViewOfFile {name}")));
        }

        // The section's size isn't given back. The first region of the view is, and a section
        // never shrinks once made. A section made with SEC_RESERVE can leave pages past the
        // first ones uncommitted, so only committed pages count.
        let mut info = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: `info` is the buffer the size names.
        let filled = unsafe {
            VirtualQuery(
                Some(view.Value as *const c_void),
                &mut info,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        let len = if filled != 0 && info.State == MEM_COMMIT {
            info.RegionSize
        } else {
            0
        };

        let mutex = Mutex::named(&format!("{name}_mutex"))?;
        Ok(Self {
            handle,
            view: view.Value as *mut u8,
            len,
            mutex,
            made,
        })
    }

    pub(crate) fn len(&self) -> usize {
        self.len
    }

    /// Up to `max` bytes from the start, copied out.
    pub(crate) fn read(&self, max: usize) -> Vec<u8> {
        let n = max.min(self.len);
        let mut out = vec![0u8; n];
        // SAFETY: `n` is within the committed view. Another process may write meanwhile, which
        // can only give torn bytes, and those are parsed with bounds.
        unsafe { std::ptr::copy_nonoverlapping(self.view, out.as_mut_ptr(), n) };
        out
    }

    /// Writes at the start. False when the map is too short for it.
    pub(crate) fn write(&self, bytes: &[u8]) -> bool {
        if bytes.len() > self.len {
            return false;
        }
        // SAFETY: within the committed view, which was mapped for writing.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.view, bytes.len()) };
        true
    }
}

impl Drop for Map {
    fn drop(&mut self) {
        // SAFETY: the view and the handle are ours.
        unsafe {
            let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                Value: self.view as *mut c_void,
            });
            let _ = CloseHandle(self.handle);
        }
    }
}

/// Names in 256-byte slots, ended by an empty slot or the view's end. A slot with no NUL is
/// skipped rather than read past.
pub(crate) fn read_names(bytes: &[u8]) -> Vec<String> {
    let mut names = Vec::new();

    for slot in bytes.as_chunks::<NAME_LEN>().0.iter().take(MAX_SENDERS) {
        if slot[0] == 0 {
            break;
        }

        let Some(end) = slot.iter().position(|b| *b == 0) else {
            continue;
        };
        names.push(String::from_utf8_lossy(&slot[..end]).into_owned());
    }

    names
}

/// The list as it's written back: sorted as Spout's `std::set` keeps it, in as many slots as
/// the map holds.
pub(crate) fn write_names(len: usize, names: &[String]) -> Vec<u8> {
    let slots = (len / NAME_LEN).min(MAX_SENDERS);
    let mut out = vec![0u8; slots * NAME_LEN];

    let mut sorted = names.to_vec();
    sorted.sort();
    for (slot, name) in out.as_chunks_mut::<NAME_LEN>().0.iter_mut().zip(&sorted) {
        let n = name.as_bytes();
        slot[..n.len()].copy_from_slice(n);
    }

    out
}

/// `SharedTextureInfo` from SpoutSenderNames.h: 280 bytes, little endian, no padding.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Info {
    pub(crate) share_handle: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) format: u32,
    /// The sending program. rox writes its file name alone, since a folder can carry the
    /// user's name.
    pub(crate) description: String,
    pub(crate) partner_id: u32,
}

impl Info {
    pub(crate) fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < INFO_LEN {
            return None;
        }

        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let text = &bytes[20..276];
        let end = text.iter().position(|b| *b == 0).unwrap_or(text.len());

        Some(Self {
            share_handle: word(0),
            width: word(4),
            height: word(8),
            format: word(12),
            description: String::from_utf8_lossy(&text[..end]).into_owned(),
            partner_id: word(276),
        })
    }

    pub(crate) fn bytes(&self) -> [u8; INFO_LEN] {
        let mut out = [0u8; INFO_LEN];
        out[0..4].copy_from_slice(&self.share_handle.to_le_bytes());
        out[4..8].copy_from_slice(&self.width.to_le_bytes());
        out[8..12].copy_from_slice(&self.height.to_le_bytes());
        out[12..16].copy_from_slice(&self.format.to_le_bytes());

        // One byte short of the field, so it always ends in a NUL.
        let text = self.description.as_bytes();
        let n = text.len().min(255);
        out[20..20 + n].copy_from_slice(&text[..n]);

        out[276..280].copy_from_slice(&self.partner_id.to_le_bytes());
        out
    }
}

/// A Direct3D 11 device of this crate's own, on the adapter the LUID names, or the default
/// hardware adapter without one.
pub(crate) fn device(
    adapter_luid: Option<[u8; 8]>,
) -> Result<(ID3D11Device, ID3D11DeviceContext), Error> {
    let adapter = match adapter_luid {
        Some(luid) => Some(adapter(luid)?),
        None => None,
    };
    let driver = if adapter.is_some() {
        D3D_DRIVER_TYPE_UNKNOWN
    } else {
        D3D_DRIVER_TYPE_HARDWARE
    };
    let levels = [
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
    ];

    let mut device = None;
    let mut context = None;
    // SAFETY: out pointers to locals that outlive the call.
    unsafe {
        D3D11CreateDevice(
            adapter.as_ref(),
            driver,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
    }
    .map_err(|e| platform("D3D11CreateDevice", e))?;

    match (device, context) {
        (Some(device), Some(context)) => Ok((device, context)),
        _ => Err(Error::Platform("D3D11CreateDevice made nothing".into())),
    }
}

fn adapter(luid: [u8; 8]) -> Result<IDXGIAdapter, Error> {
    // SAFETY: plain factory creation and enumeration.
    let factory: IDXGIFactory1 =
        unsafe { CreateDXGIFactory1() }.map_err(|e| platform("CreateDXGIFactory1", e))?;

    for index in 0.. {
        // SAFETY: an index past the last adapter answers an error, which ends the loop.
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(index) }) else {
            break;
        };
        // SAFETY: GetDesc1 fills a plain struct.
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };

        let mut bytes = [0u8; 8];
        bytes[..4].copy_from_slice(&desc.AdapterLuid.LowPart.to_le_bytes());
        bytes[4..].copy_from_slice(&desc.AdapterLuid.HighPart.to_le_bytes());
        if bytes == luid {
            return adapter.cast().map_err(|e| platform("IDXGIAdapter", e));
        }
    }

    Err(Error::Platform("no adapter with that LUID".into()))
}

#[cfg(test)]
mod tests;
