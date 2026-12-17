//! A test renderer for the GPU texture: one colour over the whole target,
//! turning through the hues a little each frame, so a frame that never shows
//! or a frame shown twice is easy to see. The contract is
//! `docs/03-implementation/11-renderers.md`.
//!
//! On Windows it opens the texture `hello` lends with Direct3D 11, on the
//! adapter whose LUID `hello` names, clears it, waits for its own GPU work
//! and announces `t`. Anywhere it can't, Linux and macOS included, it fills
//! the slots with the same colour and announces those, as every renderer
//! lent a texture has to be able to.
//!
//! rox's lines are read with a few string searches, as in the plasma example.

use std::io::{BufRead, Write};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use rox_frames::{Spec, Writer, announce};

const RATE: u64 = 60;

/// How far round the hue circle each frame turns, in turns.
const STEP: f32 = 1.0 / 240.0;

fn main() {
    if let Err(why) = run() {
        // stderr goes to rox's log, a line at a time.
        eprintln!("swatch: {why}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let width = env_number("ROX_FRAMES_WIDTH")?;
    let height = env_number("ROX_FRAMES_HEIGHT")?;

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut stdin = std::io::stdin().lock();
        let mut line = Vec::new();

        while matches!(stdin.read_until(b'\n', &mut line), Ok(n) if n > 0) {
            if tx
                .send(String::from_utf8_lossy(&line).into_owned())
                .is_err()
            {
                return;
            }
            line.clear();
        }
    });

    let Ok(hello) = rx.recv() else {
        return Err("no hello from rox".into());
    };
    if after(&hello, "hello").is_none() {
        return Err("the first line wasn't hello".into());
    }

    let spec = Spec::new(width, height).map_err(|e| e.to_string())?;
    let handle = number(&hello, "handle").unwrap_or(0.0) as u64;
    // SAFETY: this is the only writer of the mapping rox lent this process.
    let mut writer = unsafe { Writer::open(mapping(handle)?, spec) }.map_err(|e| e.to_string())?;

    // The slots are the way back whenever the texture can't be had or fails.
    let mut texture = match after(&hello, "texture") {
        Some(lent) => match gpu::Texture::open(lent) {
            Ok(texture) => {
                eprintln!("swatch: drawing into the GPU texture");
                Some(texture)
            }
            Err(why) => {
                eprintln!("swatch: no GPU texture, the slots it is: {why}");
                None
            }
        },
        None => {
            eprintln!("swatch: no texture in hello, the slots it is");
            None
        }
    };

    // rox can hold it lower, in hello or in a line of its own. `null` lifts that.
    let held = |line: &str| {
        let limit = number(line, "max_fps").map_or(RATE, |fps| fps as u64);
        Duration::from_nanos(1_000_000_000 / limit.clamp(1, RATE))
    };
    let mut frame_time = held(&hello);
    let mut stdout = std::io::stdout().lock();
    let mut due = Instant::now();
    let mut paused = false;
    let mut hue = 0.0f32;
    let mut n = 0u64;

    loop {
        let now = Instant::now();
        if !paused && now >= due {
            let colour = rgb(hue);

            let mut line = None;
            if let Some(gpu) = &texture {
                match gpu.fill(colour) {
                    Ok(()) => line = Some(format!("t {n}\n")),
                    Err(why) => {
                        eprintln!("swatch: the GPU texture failed, the slots it is: {why}");
                        texture = None;
                    }
                }
            }
            let line = match line {
                Some(line) => line,
                None => {
                    let slot = writer.frame(n, |pixels| fill(pixels, colour));
                    announce(n, slot)
                }
            };

            stdout
                .write_all(line.as_bytes())
                .and_then(|_| stdout.flush())
                .map_err(|e| format!("stdout: {e}"))?;

            // STEP is for a frame at RATE, so the colours turn as fast under a limit.
            hue = (hue + STEP * RATE as f32 * frame_time.as_secs_f32()).fract();
            n += 1;
            due = (due + frame_time).max(now);
        }

        let next = if paused {
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            rx.recv_timeout(due.saturating_duration_since(Instant::now()))
        };
        match next {
            Ok(line) => {
                if let Some(on) = after(&line, "pause") {
                    paused = on.starts_with("true");
                }
                if after(&line, "max_fps").is_some() {
                    frame_time = held(&line);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

/// A fully saturated colour at `hue` turns round the circle, as sRGB bytes.
fn rgb(hue: f32) -> [u8; 4] {
    let channel = |offset: f32| {
        let h = (hue + offset).fract() * 6.0;
        let v = (h - 3.0).abs() - 1.0;
        (v.clamp(0.0, 1.0) * 255.0) as u8
    };

    [channel(0.0), channel(2.0 / 3.0), channel(1.0 / 3.0), 255]
}

fn fill(pixels: &mut [u8], colour: [u8; 4]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        *pixel = colour;
    }
}

/// The text right after `"key":`.
fn after<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let quoted = format!("\"{key}\":");
    line.find(&quoted).map(|at| &line[at + quoted.len()..])
}

/// The number right after `"key":`.
fn number(line: &str, key: &str) -> Option<f64> {
    let rest = after(line, key)?;
    let end = rest.find([',', '}', ']']).unwrap_or(rest.len());
    rest[..end].trim().parse().ok()
}

/// The string right after `"key":`.
#[cfg_attr(not(windows), allow(dead_code))]
fn text<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    after(line, key)?.split('"').nth(1)
}

fn env_number(name: &str) -> Result<u32, String> {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| format!("{name} isn't set to a number"))
}

/// The mapping rox lent: fd 3 on Unix, named by `ROX_FRAMES_FD`.
#[cfg(unix)]
fn mapping(_handle: u64) -> Result<rox_frames::Handle<'static>, String> {
    let fd = env_number("ROX_FRAMES_FD")? as i32;

    // SAFETY: rox opened this fd for this process, and nothing here closes it.
    Ok(unsafe { std::os::fd::BorrowedFd::borrow_raw(fd) })
}

/// The mapping rox lent: the section handle `hello` names.
#[cfg(windows)]
fn mapping(handle: u64) -> Result<rox_frames::Handle<'static>, String> {
    use std::os::windows::io::{BorrowedHandle, RawHandle};

    // SAFETY: rox duplicated the section into this process as `handle`, and
    // nothing here closes it.
    Ok(unsafe { BorrowedHandle::borrow_raw(handle as usize as RawHandle) })
}

/// No texture is lent off Windows here: the Vulkan import on Linux is in the guide.
#[cfg(not(windows))]
mod gpu {
    pub struct Texture;

    impl Texture {
        pub fn open(_lent: &str) -> Result<Texture, String> {
            Err("this example opens the texture on Windows only".into())
        }

        pub fn fill(&self, _colour: [u8; 4]) -> Result<(), String> {
            Ok(())
        }
    }
}

/// The texture rox lends on Windows, opened with Direct3D 11.
#[cfg(windows)]
mod gpu {
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::{HANDLE, HMODULE};
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::Win32::Graphics::Dxgi::*;
    use windows::core::{BOOL, Interface};

    /// Longer than any frame should take. A frame not done by then is
    /// dropped from the texture and the slots carry on.
    const FRAME_WAIT: Duration = Duration::from_secs(1);

    pub struct Texture {
        context: ID3D11DeviceContext,
        target: ID3D11RenderTargetView,
        done: ID3D11Query,
        _texture: ID3D11Texture2D,
    }

    impl Texture {
        /// `lent` is `hello` from its `texture` key on.
        pub fn open(lent: &str) -> Result<Texture, String> {
            if super::text(lent, "handle_type") != Some("d3d11-texture") {
                return Err("the texture isn't a Direct3D 11 one".into());
            }
            let handle = super::number(lent, "handle").ok_or("no handle")? as u64;
            let luid = super::text(lent, "adapter_luid").ok_or("no adapter_luid")?;

            let adapter = adapter(luid)?;
            let (device, context) = device(&adapter)?;
            let device: ID3D11Device1 = device
                .cast()
                .map_err(|e| format!("no Direct3D 11.1 device: {e}"))?;

            // SAFETY: rox duplicated the handle into this process as `handle`.
            // A failed open leaves it unused.
            let texture: ID3D11Texture2D =
                unsafe { device.OpenSharedResource1(HANDLE(handle as usize as *mut _)) }
                    .map_err(|e| format!("OpenSharedResource1: {e}"))?;

            // The texture is typeless. A clear through an sRGB view takes
            // linear values and stores them encoded, which is what rox samples.
            let view = D3D11_RENDER_TARGET_VIEW_DESC {
                Format: DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
                ViewDimension: D3D11_RTV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_RENDER_TARGET_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_RTV { MipSlice: 0 },
                },
            };
            // SAFETY: the view describes the texture just opened, and `target`
            // is written by the call.
            let target = unsafe {
                let mut target = None;
                device
                    .CreateRenderTargetView(&texture, Some(&view), Some(&mut target))
                    .map_err(|e| format!("the render target view: {e}"))?;
                target.ok_or("no render target view")?
            };

            let query = D3D11_QUERY_DESC {
                Query: D3D11_QUERY_EVENT,
                MiscFlags: 0,
            };
            // SAFETY: `done` is written by the call.
            let done = unsafe {
                let mut done = None;
                device
                    .CreateQuery(&query, Some(&mut done))
                    .map_err(|e| format!("the event query: {e}"))?;
                done.ok_or("no event query")?
            };

            Ok(Texture {
                context,
                target,
                done,
                _texture: texture,
            })
        }

        /// Clears the texture to `colour` and returns once the GPU has done
        /// it, which is when rox may be told. rox never waits on this.
        pub fn fill(&self, colour: [u8; 4]) -> Result<(), String> {
            let linear = colour.map(|byte| to_linear(byte as f32 / 255.0));
            let rgba = [linear[0], linear[1], linear[2], colour[3] as f32 / 255.0];

            // SAFETY: the view and query are live on this context, and
            // GetData writes one BOOL into `finished`.
            unsafe {
                self.context.ClearRenderTargetView(&self.target, &rgba);
                self.context.End(&self.done);
                self.context.Flush();

                let until = Instant::now() + FRAME_WAIT;
                loop {
                    let mut finished = BOOL(0);
                    self.context
                        .GetData(
                            &self.done,
                            Some(&mut finished as *mut _ as _),
                            std::mem::size_of::<BOOL>() as u32,
                            0,
                        )
                        .map_err(|e| format!("the event query: {e}"))?;
                    if finished.as_bool() {
                        return Ok(());
                    }
                    if Instant::now() >= until {
                        return Err("the GPU took over a second on one frame".into());
                    }
                    std::thread::yield_now();
                }
            }
        }
    }

    fn to_linear(v: f32) -> f32 {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }

    /// The adapter whose LUID, as its bytes lie in memory, is `hex`. A shared
    /// texture opens only on the adapter that made it.
    fn adapter(hex: &str) -> Result<IDXGIAdapter1, String> {
        // SAFETY: plain factory creation and enumeration; each result is checked.
        unsafe {
            let factory: IDXGIFactory1 =
                CreateDXGIFactory1().map_err(|e| format!("no DXGI factory: {e}"))?;

            for at in 0.. {
                let Ok(adapter) = factory.EnumAdapters1(at) else {
                    break;
                };
                let Ok(desc) = adapter.GetDesc1() else {
                    continue;
                };

                let luid = desc.AdapterLuid;
                let mut bytes = [0u8; 8];
                bytes[..4].copy_from_slice(&luid.LowPart.to_le_bytes());
                bytes[4..].copy_from_slice(&luid.HighPart.to_le_bytes());
                let ours: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();

                if ours == hex {
                    return Ok(adapter);
                }
            }
        }

        Err(format!("no adapter has the LUID {hex}"))
    }

    fn device(adapter: &IDXGIAdapter1) -> Result<(ID3D11Device, ID3D11DeviceContext), String> {
        let mut device = None;
        let mut context = None;

        // SAFETY: both outputs are written by the call and checked after.
        unsafe {
            D3D11CreateDevice(
                adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }
        .map_err(|e| format!("no Direct3D 11 device: {e}"))?;

        Ok((device.ok_or("no device")?, context.ok_or("no context")?))
    }
}
