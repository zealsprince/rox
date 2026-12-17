//! A Spout receiver on a thread and a Direct3D 11 device of its own.
//!
//! The sender's texture is another program's memory, so it's opened only here, never on a
//! device that draws rox. What leaves this thread is pixels in memory rox allocated. A driver
//! that hangs on the stranger's texture hangs this thread alone: nothing waits on it, and its
//! heartbeat going quiet turns the status to stopped.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_STAGING, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB,
    DXGI_FORMAT_B8G8R8X8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
};

use super::{INFO_LEN, Info, Map, Mutex, device};
use crate::{Error, Frame, MAX_SIDE, SenderId, Status};

const TICK: Duration = Duration::from_millis(16);

/// Past this without a heartbeat the thread is taken to be stuck in the driver.
const QUIET: Duration = Duration::from_secs(3);

pub(crate) struct Receiver {
    shared: Arc<Shared>,
}

struct Shared {
    stop: AtomicBool,
    started: Instant,
    beat_ms: AtomicU64,
    status: StdMutex<Status>,
    frame: StdMutex<Option<Arc<Frame>>>,
}

impl Receiver {
    pub(crate) fn open(id: &SenderId, adapter_luid: Option<[u8; 8]>) -> Result<Self, Error> {
        if id.name.is_empty() || id.name.len() > 255 || id.name.contains('\0') {
            return Err(Error::BadName);
        }

        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            started: Instant::now(),
            beat_ms: AtomicU64::new(0),
            status: StdMutex::new(Status::Waiting),
            frame: StdMutex::new(None),
        });

        let name = id.name.clone();
        let thread = shared.clone();
        std::thread::Builder::new()
            .name("rox-share receiver".into())
            .spawn(move || run(name, adapter_luid, thread))
            .map_err(|e| super::platform("receiver thread", e))?;

        Ok(Self { shared })
    }

    pub(crate) fn frame(&self, after: u64) -> Option<Arc<Frame>> {
        let frame = self.shared.frame.lock().unwrap();
        frame.as_ref().filter(|f| f.serial > after).cloned()
    }

    pub(crate) fn status(&self) -> Status {
        let status = self.shared.status.lock().unwrap().clone();
        if matches!(
            status,
            Status::Stopped(
                Error::DeviceLost | Error::Unsupported | Error::BadName | Error::Platform(_)
            )
        ) {
            return status;
        }

        let beat = Duration::from_millis(self.shared.beat_ms.load(Ordering::Relaxed));
        if self.shared.started.elapsed().saturating_sub(beat) > QUIET {
            return Status::Stopped(Error::DeviceLost);
        }
        status
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

/// The sender's texture as opened, keyed by the handle the info map gave.
struct Opened {
    handle: u32,
    texture: ID3D11Texture2D,
    staging: ID3D11Texture2D,
    desc: D3D11_TEXTURE2D_DESC,
}

fn run(name: String, adapter_luid: Option<[u8; 8]>, shared: Arc<Shared>) {
    let set = |s: Status| *shared.status.lock().unwrap() = s;

    let (device, context) = match device(adapter_luid) {
        Ok(made) => made,
        Err(err) => {
            set(Status::Stopped(err));
            return;
        }
    };

    let access = match Mutex::named(&format!("{name}_SpoutAccessMutex")) {
        Ok(access) => access,
        Err(err) => {
            set(Status::Stopped(err));
            return;
        }
    };

    let mut opened: Option<Opened> = None;
    let mut refused: Option<u32> = None;
    let mut serial = 0u64;

    while !shared.stop.load(Ordering::Relaxed) {
        let beat = shared.started.elapsed().as_millis() as u64;
        shared.beat_ms.store(beat, Ordering::Relaxed);
        std::thread::sleep(TICK);

        // Opened afresh each time, so a sender that's gone reads as gone: holding the map
        // would keep it alive.
        let Some(info) = read_info(&name) else {
            if opened.take().is_some() || refused.take().is_some() {
                set(Status::Waiting);
            }
            continue;
        };
        if info.share_handle == 0 {
            set(Status::Waiting);
            continue;
        }

        if opened.as_ref().map(|o| o.handle) != Some(info.share_handle) {
            opened = None;
            if refused == Some(info.share_handle) {
                continue;
            }

            match open(&device, info.share_handle) {
                Ok(o) => {
                    refused = None;
                    opened = Some(o);
                }
                Err(err) => {
                    log(&name, &err);
                    refused = Some(info.share_handle);
                    set(Status::Stopped(err));
                    continue;
                }
            }
        }
        let o = opened.as_ref().unwrap();

        let Some(lock) = access.try_lock() else {
            continue;
        };
        // SAFETY: the staging texture was made from the opened texture's own description.
        unsafe {
            context.CopyResource(&o.staging, &o.texture);
            context.Flush();
        }
        drop(lock);

        match read_back(&context, o) {
            Some(rgba) => {
                serial += 1;
                *shared.frame.lock().unwrap() = Some(Arc::new(Frame {
                    width: o.desc.Width,
                    height: o.desc.Height,
                    rgba: Arc::new(rgba),
                    serial,
                }));
                set(Status::Live { name: name.clone() });
            }
            None => {
                set(Status::Stopped(Error::DeviceLost));
                return;
            }
        }
    }
}

fn read_info(name: &str) -> Option<Info> {
    let map = Map::open(name, false)?;
    let _lock = map.mutex.try_lock()?;
    Info::parse(&map.read(INFO_LEN))
}

/// Opens the sender's texture on this thread's device. Its size and format are the texture's
/// own description, never the info map's.
fn open(device: &ID3D11Device, handle: u32) -> Result<Opened, Error> {
    // Spout's receivers sign-extend the 32 bits with LongToHandle.
    let raw = HANDLE(handle as i32 as isize as *mut _);

    let mut texture: Option<ID3D11Texture2D> = None;
    // SAFETY: an out pointer to a local. A bogus handle answers an error.
    unsafe { device.OpenSharedResource(raw, &mut texture) }.map_err(|e| {
        log::debug!("OpenSharedResource: {e}");
        Error::OtherAdapter
    })?;
    let texture = texture.ok_or_else(|| Error::Platform("no texture".into()))?;

    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: fills a plain struct.
    unsafe { texture.GetDesc(&mut desc) };

    if desc.Width == 0 || desc.Height == 0 || desc.Width > MAX_SIDE || desc.Height > MAX_SIDE {
        return Err(Error::TooLarge {
            width: desc.Width,
            height: desc.Height,
        });
    }
    if swizzle(desc.Format).is_none() || desc.SampleDesc.Count != 1 || desc.ArraySize != 1 {
        return Err(Error::Platform(format!(
            "format {} isn't read",
            desc.Format.0
        )));
    }

    let staging_desc = D3D11_TEXTURE2D_DESC {
        MipLevels: 1,
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        MiscFlags: 0,
        ..desc
    };
    // SAFETY: a complete description and an out pointer to a local.
    let staging = unsafe {
        let mut staging = None;
        device
            .CreateTexture2D(&staging_desc, None, Some(&mut staging))
            .map_err(|e| super::platform("the staging texture", e))?;
        staging.ok_or_else(|| Error::Platform("no staging texture".into()))?
    };

    Ok(Opened {
        handle,
        texture,
        staging,
        desc,
    })
}

/// Which byte of a pixel is red, and whether alpha is padding.
fn swizzle(format: DXGI_FORMAT) -> Option<(bool, bool)> {
    match format {
        DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => Some((true, false)),
        DXGI_FORMAT_B8G8R8X8_UNORM => Some((true, true)),
        DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => Some((false, false)),
        _ => None,
    }
}

fn read_back(context: &ID3D11DeviceContext, o: &Opened) -> Option<Vec<u8>> {
    let (bgr, opaque) = swizzle(o.desc.Format)?;
    let (width, height) = (o.desc.Width as usize, o.desc.Height as usize);

    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: a staging texture of this device, mapped for reading.
    unsafe { context.Map(&o.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)) }.ok()?;

    let pitch = mapped.RowPitch as usize;
    let mut rgba = vec![0u8; width * height * 4];
    if pitch >= width * 4 {
        for (y, row) in rgba.chunks_exact_mut(width * 4).enumerate() {
            // SAFETY: the map holds `height` rows of `pitch` bytes.
            let from = unsafe {
                std::slice::from_raw_parts((mapped.pData as *const u8).add(y * pitch), width * 4)
            };
            row.copy_from_slice(from);
        }
    }
    // SAFETY: mapped above.
    unsafe { context.Unmap(&o.staging, 0) };

    for px in rgba.as_chunks_mut::<4>().0 {
        if bgr {
            px.swap(0, 2);
        }
        if opaque {
            px[3] = 255;
        }
    }
    Some(rgba)
}

fn log(name: &str, err: &Error) {
    log::warn!("Spout receiver for {name:?}: {err}");
}
