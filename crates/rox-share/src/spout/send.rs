//! A Spout sender on a thread and a Direct3D 11 device of its own.
//!
//! The texture receivers open is made here with a legacy shared handle, which any process in
//! the session can open and write. rox only ever writes it, so a stranger writing it changes
//! what receivers see and nothing rox shows.

use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_RESOURCE_MISC_SHARED,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11Device, ID3D11Device1, ID3D11DeviceContext,
    ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{IDXGIKeyedMutex, IDXGIResource};
use windows::Win32::System::Threading::{CreateSemaphoreA, ReleaseSemaphore, WaitForSingleObject};
use windows::core::{HRESULT, Interface, PCSTR};

use super::{ACTIVE, INFO_LEN, Info, LIST, MAX_SENDERS, Map, Mutex, NAME_LEN, device, platform};
use crate::{Error, MAX_SIDE, Picture, Status, Texture};

/// A receiver polls, and Spout has no new-frame event, so the thread looks for a new picture
/// about once a display frame at 60 Hz.
const TICK: Duration = Duration::from_millis(8);

const UNREGISTER_TRIES: u32 = 50;

pub(crate) struct Sender {
    tx: mpsc::Sender<Picture>,
    status: Arc<StdMutex<Status>>,
}

impl Sender {
    pub(crate) fn start(name: &str) -> Result<Self, Error> {
        let (tx, rx) = mpsc::channel();
        let status = Arc::new(StdMutex::new(Status::Waiting));

        let wanted = name.to_string();
        let shared = status.clone();
        std::thread::Builder::new()
            .name("rox-share sender".into())
            .spawn(move || run(wanted, rx, shared))
            .map_err(|e| platform("sender thread", e))?;

        Ok(Self { tx, status })
    }

    pub(crate) fn publish(&self, picture: Picture) {
        let _ = self.tx.send(picture);
    }

    pub(crate) fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }
}

/// The picture to copy from.
enum Source {
    Pixels {
        width: u32,
        height: u32,
        bgra: Vec<u8>,
        fresh: bool,
    },
    Texture {
        texture: Texture,
        opened: Option<(ID3D11Texture2D, IDXGIKeyedMutex)>,
    },
}

impl Source {
    fn size(&self) -> (u32, u32) {
        match self {
            Source::Pixels { width, height, .. } => (*width, *height),
            Source::Texture { texture, .. } => (texture.width, texture.height),
        }
    }

    fn adapter(&self) -> Option<[u8; 8]> {
        match self {
            Source::Pixels { .. } => None,
            Source::Texture { texture, .. } => Some(texture.adapter_luid),
        }
    }
}

/// The device and the texture receivers open.
struct Out {
    adapter: Option<[u8; 8]>,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    texture: Option<(ID3D11Texture2D, u32, u32, u32)>,
}

/// The name as registered, and the objects Spout pairs with it.
struct Registered {
    name: String,
    list: Map,
    info: Map,
    access: Mutex,
    count: HANDLE,
    written: Option<Info>,
}

impl Drop for Registered {
    fn drop(&mut self) {
        // SAFETY: ours to close.
        unsafe {
            let _ = CloseHandle(self.count);
        }
    }
}

fn run(wanted: String, rx: mpsc::Receiver<Picture>, status: Arc<StdMutex<Status>>) {
    let set = |s: Status| *status.lock().unwrap() = s;

    let mut source: Option<Source> = None;
    let mut out: Option<Out> = None;
    let mut registered: Option<Registered> = None;

    loop {
        match rx.recv_timeout(TICK) {
            Ok(picture) => source = Some(take(picture)),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        while let Ok(picture) = rx.try_recv() {
            source = Some(take(picture));
        }

        let Some(src) = source.as_mut() else {
            continue;
        };

        if let Err(err) = tick(&wanted, src, &mut out, &mut registered) {
            set(Status::Stopped(err));
            break;
        }
        if let Some(reg) = registered.as_ref() {
            set(Status::Live {
                name: reg.name.clone(),
            });
        }
    }

    if let Some(reg) = registered.take() {
        unregister(&reg);
    }
}

fn take(picture: Picture) -> Source {
    match picture {
        Picture::Pixels {
            width,
            height,
            rgba,
            ..
        } => {
            let mut bgra = rgba.as_ref().clone();
            bgra.truncate(width as usize * height as usize * 4);
            for px in bgra.as_chunks_mut::<4>().0 {
                px.swap(0, 2);
            }
            Source::Pixels {
                width,
                height,
                bgra,
                fresh: true,
            }
        }
        Picture::Texture(texture) => Source::Texture {
            texture,
            opened: None,
        },
    }
}

fn tick(
    wanted: &str,
    src: &mut Source,
    out: &mut Option<Out>,
    registered: &mut Option<Registered>,
) -> Result<(), Error> {
    let (width, height) = src.size();
    if width == 0 || height == 0 {
        return Ok(());
    }
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err(Error::TooLarge { width, height });
    }

    // The device follows the source's adapter, since a shared texture opens only there.
    let adapter = src.adapter();
    if out.as_ref().is_none_or(|o| o.adapter != adapter) {
        let (device, context) = device(adapter)?;
        *out = Some(Out {
            adapter,
            device,
            context,
            texture: None,
        });
        if let Source::Texture { opened, .. } = src {
            *opened = None;
        }
    }
    let out = out.as_mut().unwrap();

    let stale = out
        .texture
        .as_ref()
        .is_none_or(|(_, w, h, _)| (*w, *h) != (width, height));
    if stale {
        out.texture = Some(shared_texture(&out.device, width, height)?);
    }
    let (texture, _, _, handle) = out.texture.clone().unwrap();

    if registered.is_none() {
        *registered = register(wanted)?;
    }
    let Some(reg) = registered.as_mut() else {
        return Ok(());
    };

    let info = Info {
        share_handle: handle,
        width,
        height,
        format: DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32,
        description: program(),
        partner_id: 0,
    };
    if reg.written.as_ref() != Some(&info) {
        let Some(_lock) = reg.info.mutex.try_lock() else {
            return Ok(());
        };
        if !reg.info.write(&info.bytes()) {
            return Err(Error::Platform("the sender's info map is too short".into()));
        }
        reg.written = Some(info);
    }

    match src {
        Source::Pixels {
            width, bgra, fresh, ..
        } => {
            if !*fresh {
                return Ok(());
            }
            let Some(_lock) = reg.access.try_lock() else {
                return Ok(());
            };

            // SAFETY: `bgra` holds the whole picture at `width * 4` bytes a row, the
            // texture's own size and format.
            unsafe {
                out.context
                    .UpdateSubresource(&texture, 0, None, bgra.as_ptr() as _, *width * 4, 0);
                out.context.Flush();
            }
            bump(reg.count);
            *fresh = false;
            alive(&out.device)?;
        }

        Source::Texture {
            texture: from,
            opened,
        } => {
            if opened.is_none() {
                *opened = Some(open_own(&out.device, &from.handle)?);
            }
            let (from_texture, keyed) = opened.as_ref().unwrap();

            if !try_acquire(keyed, 1) {
                return Ok(());
            }

            // A receiver holding the access mutex keeps the frame waiting under key 1, so the
            // next tick tries again with it.
            let Some(lock) = reg.access.try_lock() else {
                // SAFETY: taken above with key 1.
                unsafe { keyed.ReleaseSync(1) }.ok();
                return Ok(());
            };

            // SAFETY: the same size and format, both on this device.
            unsafe {
                out.context.CopyResource(&texture, from_texture);
                out.context.Flush();
            }
            bump(reg.count);
            drop(lock);
            alive(&out.device)?;

            // SAFETY: taken above with key 1.
            unsafe { keyed.ReleaseSync(0) }.ok();
        }
    }

    Ok(())
}

fn alive(device: &ID3D11Device) -> Result<(), Error> {
    // SAFETY: a plain query on a live device.
    unsafe { device.GetDeviceRemovedReason() }.map_err(|e| {
        log::warn!("the Spout sender's device was removed: {e}");
        Error::DeviceLost
    })
}

/// The texture receivers open: what Spout's own senders make, B8G8R8A8 with
/// `D3D11_RESOURCE_MISC_SHARED`, a legacy handle and no keyed mutex.
fn shared_texture(
    device: &ID3D11Device,
    width: u32,
    height: u32,
) -> Result<(ID3D11Texture2D, u32, u32, u32), Error> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
        CPUAccessFlags: 0,
        MiscFlags: D3D11_RESOURCE_MISC_SHARED.0 as u32,
    };

    // SAFETY: a complete description and an out pointer to a local.
    let texture = unsafe {
        let mut texture = None;
        device
            .CreateTexture2D(&desc, None, Some(&mut texture))
            .map_err(|e| platform("the Spout texture", e))?;
        texture.ok_or_else(|| Error::Platform("no Spout texture".into()))?
    };

    let resource: IDXGIResource = texture.cast().map_err(|e| platform("IDXGIResource", e))?;
    // SAFETY: a texture made with MISC_SHARED.
    let handle =
        unsafe { resource.GetSharedHandle() }.map_err(|e| platform("GetSharedHandle", e))?;

    // Spout carries the handle in 32 bits and receivers sign-extend it.
    Ok((texture, width, height, handle.0 as usize as u32))
}

/// A texture rox made, opened on the sender's device. rox never imports a renderer's memory,
/// since a lying import can crash the driver in the importing process. This is rox's own.
fn open_own(
    device: &ID3D11Device,
    handle: &OwnedHandle,
) -> Result<(ID3D11Texture2D, IDXGIKeyedMutex), Error> {
    let device1: ID3D11Device1 = device.cast().map_err(|e| platform("ID3D11Device1", e))?;
    // SAFETY: an NT handle this process holds open for the call.
    let texture: ID3D11Texture2D =
        unsafe { device1.OpenSharedResource1(HANDLE(handle.as_raw_handle())) }
            .map_err(|e| platform("opening rox's texture", e))?;
    let keyed: IDXGIKeyedMutex = texture.cast().map_err(|e| platform("its keyed mutex", e))?;
    Ok((texture, keyed))
}

/// `AcquireSync` answers a timeout with WAIT_TIMEOUT, a success code the wrapper's `Result`
/// can't tell from S_OK.
fn try_acquire(keyed: &IDXGIKeyedMutex, key: u64) -> bool {
    // SAFETY: the vtable call on a live interface, with its own pointer.
    let hr = unsafe { (Interface::vtable(keyed).AcquireSync)(Interface::as_raw(keyed), key, 0) };
    hr == HRESULT(0)
}

/// The frame count: taken with a zero wait and released by two, a net one a frame, as Spout's
/// senders do.
fn bump(count: HANDLE) {
    // SAFETY: a live semaphore and a zero timeout.
    unsafe {
        if WaitForSingleObject(count, 0) == WAIT_OBJECT_0 {
            let _ = ReleaseSemaphore(count, 2, None);
        }
    }
}

/// The program's file name without its folder, which can carry the user's name.
fn program() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "rox".into())
}

/// Adds the name to the list, as `wanted` or with `_1`, `_2` appended when it's taken. None
/// when the list's mutex is held: the next tick tries again.
fn register(wanted: &str) -> Result<Option<Registered>, Error> {
    let list = Map::create(LIST, MAX_SENDERS * NAME_LEN)?;
    let Some(lock) = list.mutex.try_lock() else {
        return Ok(None);
    };

    // A sender that died without unregistering leaves its name listed and its info map gone.
    // Spout's own senders drop those names the same way.
    let mut names = super::read_names(&list.read(list.len()));
    let listed = names.len();
    names.retain(|name| Map::open(name, false).is_some());
    if names.len() != listed {
        list.write(&super::write_names(list.len(), &names));
    }

    let slots = (list.len() / NAME_LEN).min(MAX_SENDERS);
    if names.len() >= slots {
        return Err(Error::Platform("the Spout sender list is full".into()));
    }

    let mut picked = None;
    for n in 0..100 {
        let name = if n == 0 {
            wanted.to_string()
        } else {
            format!("{wanted}_{n}")
        };
        if name.len() >= NAME_LEN || names.contains(&name) {
            continue;
        }

        // A map of that name that someone else made is theirs, listed or not.
        let info = Map::create(&name, INFO_LEN)?;
        if info.made && info.len() >= INFO_LEN {
            picked = Some((name, info));
            break;
        }
    }
    let Some((name, info)) = picked else {
        return Err(Error::NameTaken);
    };

    names.push(name.clone());
    list.write(&super::write_names(list.len(), &names));
    drop(lock);

    // Every new Spout sender makes itself the active one.
    if let Ok(active) = Map::create(ACTIVE, NAME_LEN)
        && let Some(_lock) = active.mutex.try_lock()
    {
        let mut slot = [0u8; NAME_LEN];
        slot[..name.len()].copy_from_slice(name.as_bytes());
        active.write(&slot);
    }

    let access = Mutex::named(&format!("{name}_SpoutAccessMutex"))?;
    let semaphore =
        std::ffi::CString::new(format!("{name}_Count_Semaphore")).map_err(|_| Error::BadName)?;
    // SAFETY: a NUL-terminated name.
    let count = unsafe { CreateSemaphoreA(None, 1, i32::MAX, PCSTR(semaphore.as_ptr() as _)) }
        .map_err(|e| platform("the frame count", e))?;

    Ok(Some(Registered {
        name,
        list,
        info,
        access,
        count,
        written: None,
    }))
}

/// Takes the name out of the list, trying the list's mutex a bounded number of times.
fn unregister(reg: &Registered) {
    for _ in 0..UNREGISTER_TRIES {
        if let Some(_lock) = reg.list.mutex.try_lock() {
            let mut names = super::read_names(&reg.list.read(reg.list.len()));
            names.retain(|n| *n != reg.name);
            reg.list.write(&super::write_names(reg.list.len(), &names));
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    if let Some(active) = Map::open(ACTIVE, true)
        && let Some(_lock) = active.mutex.try_lock()
    {
        let held = super::read_names(&active.read(NAME_LEN));
        if held.first() == Some(&reg.name) {
            active.write(&[0u8; NAME_LEN]);
        }
    }
}
