//! The first line a renderer reads, in the shape each system sends it. Every shape compiles on
//! every system, so the samples in `examples/renderers/hello` are held to this code by whichever
//! one runs the tests.

use serde_json::{Value, json};

use super::{API, COVER_SIDE, HostKind, Sizes};
use super::{SPECTRUM_BYTES, SPECTRUM_LINEAR_BINS, SPECTRUM_LOG_BINS, SPECTRUM_RATE};

pub struct Hello<'a> {
    pub sizes: Sizes,
    pub resizes: bool,
    pub settings: Option<&'a serde_json::Map<String, Value>>,
    pub host: HostKind,
    pub locale: &'a str,
    /// The most frames a second to draw, with nothing said when there's no limit.
    pub max_fps: Option<u32>,
}

/// Where the renderer finds a block: an fd's number on Linux and macOS, and on Windows a handle's
/// value in the renderer's own process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Fd(u32),
    Handle(u64),
}

impl At {
    fn name(self, mut block: Value) -> Value {
        match self {
            At::Fd(fd) => block["fd"] = fd.into(),
            At::Handle(handle) => block["handle"] = handle.into(),
        }

        block
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Blocks {
    pub frames: At,
    pub cover: Option<At>,
    pub texture: Option<Texture>,
    pub spectrum: Option<At>,
}

/// Everything an importer has to repeat, as the raw numbers of the API that made it.
#[derive(Clone, Debug, PartialEq)]
pub enum Texture {
    Vulkan {
        fd: u32,
        width: u32,
        height: u32,
        allocation_size: u64,
        memory_type: u32,
        format: i32,
        view_formats: Vec<i32>,
        flags: u32,
        usage: u32,
        tiling: i32,
        layout: i32,
        device_uuid: [u8; 16],
        driver_uuid: [u8; 16],
    },
    Direct3d11 {
        handle: u64,
        width: u32,
        height: u32,
        format: u32,
        view_formats: Vec<u32>,
        bind_flags: u32,
        misc_flags: u32,
        adapter_luid: [u8; 8],
    },
}

impl Texture {
    fn value(&self) -> Value {
        match self {
            Texture::Vulkan {
                fd,
                width,
                height,
                allocation_size,
                memory_type,
                format,
                view_formats,
                flags,
                usage,
                tiling,
                layout,
                device_uuid,
                driver_uuid,
            } => json!({
                "fd": fd,
                "width": width,
                "height": height,
                "allocation_size": allocation_size,
                "memory_type": memory_type,
                "handle_type": "opaque-fd",
                "format": format,
                "view_formats": view_formats,
                "flags": flags,
                "usage": usage,
                "tiling": tiling,
                "layout": layout,
                "device_uuid": hex(device_uuid),
                "driver_uuid": hex(driver_uuid),
            }),

            Texture::Direct3d11 {
                handle,
                width,
                height,
                format,
                view_formats,
                bind_flags,
                misc_flags,
                adapter_luid,
            } => json!({
                "handle": handle,
                "width": width,
                "height": height,
                "handle_type": "d3d11-texture",
                "format": format,
                "view_formats": view_formats,
                "bind_flags": bind_flags,
                "misc_flags": misc_flags,
                "adapter_luid": hex(adapter_luid),
            }),
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn hello(said: &Hello, blocks: &Blocks) -> Value {
    let [width, height] = said.sizes.draw;
    let handle = match blocks.frames {
        At::Handle(handle) => handle,
        At::Fd(_) => 0,
    };

    let mut hello = json!({
        "hello": API,
        "width": width,
        "height": height,
        "handle": handle,
        "host": said.host.key(),
        "locale": said.locale,
    });

    if said.resizes {
        let [width, height] = said.sizes.frames;
        hello["frames"] = json!({ "width": width, "height": height });
    }
    if let Some(max_fps) = said.max_fps {
        hello["max_fps"] = max_fps.into();
    }
    if let Some(settings) = said.settings {
        hello["settings"] = Value::Object(settings.clone());
    }

    if let Some(at) = blocks.cover {
        hello["cover"] = at.name(json!({ "width": COVER_SIDE, "height": COVER_SIDE }));
    }
    if let Some(texture) = &blocks.texture {
        hello["texture"] = texture.value();
    }
    if let Some(at) = blocks.spectrum {
        hello["spectrum"] = at.name(json!({
            "bytes": SPECTRUM_BYTES,
            "log_bins": SPECTRUM_LOG_BINS,
            "linear_bins": SPECTRUM_LINEAR_BINS,
            "rate": SPECTRUM_RATE,
        }));
    }

    hello
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples(name: &str) -> Vec<Value> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/renderers/hello")
            .join(name);

        std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    /// The two lines each system's file holds: nothing lent past the frames, then everything.
    fn said(bare: At, full: Blocks) -> Vec<Value> {
        let plain = Hello {
            sizes: Sizes::fixed(1280, 720),
            resizes: false,
            settings: None,
            host: HostKind::Panel,
            locale: "en-CA",
            max_fps: None,
        };
        let nothing = Blocks {
            frames: bare,
            cover: None,
            texture: None,
            spectrum: None,
        };

        let settings = json!({ "look": "rainbow", "rate": 60 });
        let asking = Hello {
            sizes: Sizes {
                draw: [1008, 560],
                frames: [1920, 1080],
            },
            resizes: true,
            settings: settings.as_object(),
            host: HostKind::Target,
            locale: "en-CA",
            max_fps: Some(30),
        };

        vec![hello(&plain, &nothing), hello(&asking, &full)]
    }

    #[test]
    fn linux_says_what_its_sample_shows() {
        let full = Blocks {
            frames: At::Fd(3),
            cover: Some(At::Fd(4)),
            texture: Some(Texture::Vulkan {
                fd: 5,
                width: 1920,
                height: 1080,
                allocation_size: 8_847_360,
                memory_type: 0,
                format: 37,
                view_formats: vec![43, 37],
                flags: 8,
                usage: 31,
                tiling: 0,
                layout: 1,
                device_uuid: [0, 0, 0, 0, 0x10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
                driver_uuid: *b"AMD-MESA-DRV\0\0\0\0",
            }),
            spectrum: Some(At::Fd(6)),
        };

        assert_eq!(said(At::Fd(3), full), samples("linux.jsonl"));
    }

    #[test]
    fn macos_says_what_its_sample_shows() {
        let full = Blocks {
            frames: At::Fd(3),
            cover: Some(At::Fd(4)),
            texture: None,
            spectrum: Some(At::Fd(5)),
        };

        assert_eq!(said(At::Fd(3), full), samples("macos.jsonl"));
    }

    #[test]
    fn windows_says_what_its_sample_shows() {
        let full = Blocks {
            frames: At::Handle(420),
            cover: Some(At::Handle(424)),
            texture: Some(Texture::Direct3d11 {
                handle: 428,
                width: 1920,
                height: 1080,
                format: 27,
                view_formats: vec![29, 28],
                bind_flags: 168,
                misc_flags: 2050,
                adapter_luid: [0x10, 0x32, 0x54, 0x76, 1, 0, 0, 0],
            }),
            spectrum: Some(At::Handle(432)),
        };

        assert_eq!(said(At::Handle(420), full), samples("windows.jsonl"));
    }

    #[test]
    fn the_guide_shows_the_samples_word_for_word() {
        let guide = include_str!("../../../../docs/03-implementation/11-renderers.md");

        for name in ["linux.jsonl", "macos.jsonl", "windows.jsonl"] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../examples/renderers/hello")
                .join(name);
            for line in std::fs::read_to_string(path).unwrap().lines() {
                assert!(guide.contains(line), "{name} isn't in the guide: {line}");
            }
        }
    }
}
