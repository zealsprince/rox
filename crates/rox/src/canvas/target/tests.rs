use std::io::{BufRead, PipeReader, PipeWriter, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::sync::mpsc;

use rox_frames::Writer;
use rox_frames::cover::{CoverRead, CoverReader};

use super::*;

const SIZE: (u32, u32) = (16, 16);

struct Fake {
    writer: Writer,
    stdout: Arc<Mutex<Option<PipeWriter>>>,
    stdin: mpsc::Receiver<String>,
    textured: bool,
}

impl Fake {
    fn announce(&self, lines: &str) {
        if let Some(out) = self.stdout.lock().unwrap().as_mut() {
            out.write_all(lines.as_bytes()).unwrap();
        }
    }

    fn exit(&self) {
        self.stdout.lock().unwrap().take();
    }

    fn told(&self) -> Option<String> {
        self.stdin.recv_timeout(Duration::from_secs(2)).ok()
    }
}

struct FakeRun {
    stdin: Option<PipeWriter>,
    stdout: Arc<Mutex<Option<PipeWriter>>>,
    stuck: Arc<AtomicBool>,
}

impl Run for FakeRun {
    fn send(&mut self, bytes: &[u8]) -> Sent {
        if self.stuck.load(Ordering::SeqCst) {
            return Sent::Full;
        }

        match self.stdin.as_mut().map(|stdin| stdin.write_all(bytes)) {
            Some(Ok(())) => Sent::Wrote(bytes.len()),
            _ => Sent::Closed,
        }
    }

    fn exited(&self) -> bool {
        self.stdout.lock().unwrap().is_none()
    }

    fn stopped(&self) -> bool {
        false
    }

    fn stop(&mut self) {
        self.stdin.take();
        self.stdout.lock().unwrap().take();
    }
}

type Starts = Arc<Mutex<Vec<([u32; 2], serde_json::Value)>>>;

#[derive(Clone)]
struct FakeHost {
    wants: Wants,
    sessions: mpsc::Sender<Fake>,
    exits: Arc<AtomicUsize>,
    due: Arc<Mutex<Option<Duration>>>,
    refuse: Arc<Mutex<Option<Refused>>>,
    cover: Arc<Mutex<Option<Cover>>>,
    forgiven: Arc<AtomicUsize>,
    stuck: Arc<AtomicBool>,
    gpu: bool,
    resizes: bool,
    settings: Vec<RendererSetting>,
    starts: Starts,
    hellos: Arc<Mutex<Vec<Option<u32>>>>,
}

impl Host for FakeHost {
    fn wants_texture(&self) -> bool {
        self.gpu
    }

    fn resizes(&self) -> bool {
        self.resizes
    }

    fn start(
        &mut self,
        mapping: &Mapping,
        texture: Option<&gpui::ExternalTexture>,
        draw: [u32; 2],
        stored: &serde_json::Value,
        max_fps: Option<u32>,
    ) -> Result<Started, Refused> {
        if let Some(refused) = self.refuse.lock().unwrap().clone() {
            return Err(refused);
        }
        self.starts.lock().unwrap().push((draw, stored.clone()));
        self.hellos.lock().unwrap().push(max_fps);

        let textured = texture.is_some() && self.gpu;

        // SAFETY: the only writer for this mapping.
        let writer = unsafe { Writer::open(mapping.child_handle(), *mapping.spec()) }.unwrap();
        let (stdout_r, stdout_w) = std::io::pipe().unwrap();
        let (stdin_r, stdin_w) = std::io::pipe().unwrap();
        let stdout = Arc::new(Mutex::new(Some(stdout_w)));

        self.sessions
            .send(Fake {
                writer,
                stdout: stdout.clone(),
                stdin: lines_of(stdin_r),
                textured,
            })
            .unwrap();

        let run = FakeRun {
            stdin: Some(stdin_w),
            stdout,
            stuck: self.stuck.clone(),
        };

        let frames = [mapping.spec().width(), mapping.spec().height()];
        let settings = (!self.settings.is_empty()).then(|| Settled {
            declared: self.settings.clone(),
            sent: renderer_settings::values(&self.settings, stored).0,
        });
        Ok(Started {
            run: Box::new(run),
            stdout: Box::new(stdout_r),
            wants: Wants {
                texture: textured,
                resizes: self.resizes,
                ..self.wants
            },
            cover: self.cover.lock().unwrap().take(),
            draw: if self.resizes { draw } else { frames },
            settings,
        })
    }

    fn due(&self) -> Option<Duration> {
        *self.due.lock().unwrap()
    }

    fn note_exit(&self) {
        self.exits.fetch_add(1, Ordering::SeqCst);
    }

    fn name(&self) -> Option<String> {
        Some("Fake".into())
    }

    fn forgive(&self) {
        self.forgiven.fetch_add(1, Ordering::SeqCst);
        *self.due.lock().unwrap() = Some(Duration::ZERO);
    }
}

fn lines_of(pipe: PipeReader) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(pipe).lines() {
            let Ok(line) = line else { return };
            if tx.send(line).is_err() {
                return;
            }
        }
    });
    rx
}

struct Rig {
    source: Source,
    host: FakeHost,
    sessions: mpsc::Receiver<Fake>,
    cover: Option<CoverReader>,
    wakes: Arc<AtomicUsize>,
}

impl Rig {
    fn new(limits: Limits) -> Rig {
        Rig::refusing(limits, None)
    }

    fn refusing(limits: Limits, refused: Option<Refused>) -> Rig {
        Rig::granted(limits, refused, Wants::default())
    }

    fn gpu(limits: Limits) -> Rig {
        Rig::made(limits, None, Wants::default(), true)
    }

    fn granted(limits: Limits, refused: Option<Refused>, wants: Wants) -> Rig {
        Rig::made(limits, refused, wants, false)
    }

    fn made(limits: Limits, refused: Option<Refused>, wants: Wants, gpu: bool) -> Rig {
        let spec = Spec::new(SIZE.0, SIZE.1).unwrap();
        Rig::built(Build {
            limits,
            refused,
            wants,
            gpu,
            resizes: false,
            settings: Vec::new(),
            ceiling: spec,
            want: [SIZE.0, SIZE.1],
            stored: serde_json::Value::Null,
            max_fps: None,
        })
    }

    fn resizing(ceiling: (u32, u32), want: [u32; 2], gpu: bool) -> Rig {
        Rig::built(Build {
            limits: slow(),
            refused: None,
            wants: Wants::default(),
            gpu,
            resizes: true,
            settings: Vec::new(),
            ceiling: Spec::new(ceiling.0, ceiling.1).unwrap(),
            want,
            stored: serde_json::Value::Null,
            max_fps: None,
        })
    }

    fn configured(settings: serde_json::Value, stored: serde_json::Value) -> Rig {
        Rig::built(Build {
            limits: slow(),
            refused: None,
            wants: Wants::default(),
            gpu: false,
            resizes: false,
            settings: serde_json::from_value(settings).unwrap(),
            ceiling: Spec::new(SIZE.0, SIZE.1).unwrap(),
            want: [SIZE.0, SIZE.1],
            stored,
            max_fps: None,
        })
    }

    fn limited(max_fps: Option<u32>) -> Rig {
        let spec = Spec::new(SIZE.0, SIZE.1).unwrap();
        Rig::built(Build {
            limits: slow(),
            refused: None,
            wants: Wants::default(),
            gpu: false,
            resizes: false,
            settings: Vec::new(),
            ceiling: spec,
            want: [SIZE.0, SIZE.1],
            stored: serde_json::Value::Null,
            max_fps,
        })
    }

    fn built(build: Build) -> Rig {
        let Build {
            limits,
            refused,
            wants,
            gpu,
            resizes,
            settings,
            ceiling,
            want,
            stored,
            max_fps,
        } = build;
        let (tx, sessions) = mpsc::channel();
        let cover = wants.cover.then(|| Cover::create().unwrap());
        let reader = cover
            .as_ref()
            .map(|cover| CoverReader::open(cover.child_handle()).unwrap());
        let host = FakeHost {
            wants,
            cover: Arc::new(Mutex::new(cover)),
            sessions: tx,
            exits: Arc::default(),
            due: Arc::new(Mutex::new(Some(Duration::ZERO))),
            refuse: Arc::new(Mutex::new(refused)),
            forgiven: Arc::default(),
            stuck: Arc::default(),
            gpu,
            resizes,
            settings,
            starts: Arc::default(),
            hellos: Arc::default(),
        };
        let wakes = Arc::new(AtomicUsize::new(0));
        let counted = wakes.clone();
        let source = Source::spawn_with(
            "test",
            Box::new(host.clone()),
            ceiling,
            want,
            stored,
            max_fps,
            limits,
            Box::new(move || {
                counted.fetch_add(1, Ordering::SeqCst);
            }),
        );

        Rig {
            source,
            host,
            sessions,
            cover: reader,
            wakes,
        }
    }

    fn wakes(&self) -> usize {
        self.wakes.load(Ordering::SeqCst)
    }

    fn asked(&self) -> (u32, u32) {
        let mut asked = None;
        until("the ask", || {
            asked = self.source.shared.asked();
            asked.is_some()
        });
        asked.unwrap_or_default()
    }

    fn lend(&self, made: Result<(), &str>) {
        let (width, height) = self.asked();
        self.source.shared.lend(
            made.map(|()| texture(width, height))
                .map_err(str::to_string),
        );
    }

    fn session(&self) -> Fake {
        self.sessions
            .recv_timeout(Duration::from_secs(2))
            .expect("a session starts")
    }

    fn copies(&self) -> u64 {
        self.source.shared.copies.load(Ordering::SeqCst)
    }

    fn exits(&self) -> usize {
        self.host.exits.load(Ordering::SeqCst)
    }

    fn peek(&self) -> Option<Frame> {
        match self.source.shared.lock().frame.clone()? {
            Picture::Frame(frame) => Some(frame),
            Picture::External { .. } => None,
        }
    }

    fn peek_texture(&self) -> Option<u64> {
        match self.source.shared.lock().frame.clone()? {
            Picture::External { .. } => Some(self.source.shared.textures.load(Ordering::SeqCst)),
            Picture::Frame(_) => None,
        }
    }

    fn finish(mut self) {
        if let Some(thread) = self.source.stop() {
            thread.join().unwrap();
        }
    }
}

struct Build {
    limits: Limits,
    refused: Option<Refused>,
    wants: Wants,
    gpu: bool,
    resizes: bool,
    settings: Vec<RendererSetting>,
    ceiling: Spec,
    want: [u32; 2],
    stored: serde_json::Value,
    max_fps: Option<u32>,
}

#[cfg(not(windows))]
fn texture(width: u32, height: u32) -> gpui::ExternalTexture {
    gpui::ExternalTexture {
        #[cfg(unix)]
        fd: std::fs::File::open("/dev/null").unwrap().into(),
        width,
        height,
        allocation_size: u64::from(width * height * 4),
        memory_type: 0,
        format: 37,
        view_formats: vec![43, 37],
        flags: 8,
        usage: 0x1f,
        tiling: 0,
        layout: 1,
        device_uuid: [1; 16],
        driver_uuid: [2; 16],
    }
}

#[cfg(windows)]
fn texture(width: u32, height: u32) -> gpui::ExternalTexture {
    gpui::ExternalTexture {
        handle: std::fs::File::open(std::env::current_exe().unwrap())
            .unwrap()
            .into(),
        access: 0x8000_0001,
        width,
        height,
        format: 27,
        view_formats: vec![29, 28],
        bind_flags: 0xa8,
        misc_flags: 0x802,
        adapter_luid: [1; 8],
    }
}

fn pattern(n: u64) -> impl FnOnce(&mut [u8]) {
    move |pixels| pixels.fill(n as u8)
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn settle() {
    std::thread::sleep(Duration::from_millis(100));
}

fn slow() -> Limits {
    Limits {
        idle: Duration::from_secs(60),
        ..LIMITS
    }
}

fn next_said(fake: &Fake) -> serde_json::Value {
    loop {
        let line = fake.told().expect("a line");
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        if value.get("pause").is_none() {
            return value;
        }
    }
}

#[test]
fn a_renderer_that_resizes_is_told_a_size_and_shown_frames_at_it() {
    let rig = Rig::resizing((64, 32), [32, 16], false);
    let mut fake = rig.session();
    assert_eq!(
        rig.host.starts.lock().unwrap()[0].0,
        [32, 16],
        "it starts at the size the target wants"
    );
    until("running", || rig.source.status() == Status::Running);

    fake.writer.frame_at(0, 32, 16, pattern(1));
    fake.announce(
        "f 0 0
",
    );
    until("the first frame", || rig.peek().is_some());
    let frame = rig.peek().unwrap();
    assert_eq!((frame.width, frame.height), (32, 16));
    assert_eq!(frame.rgba8.len(), 32 * 16 * 4);
    rig.source.take();

    rig.source.resize([48, 24]);
    assert_eq!(
        next_said(&fake),
        serde_json::json!({ "size": { "width": 48, "height": 24 } })
    );

    fake.writer.frame_at(1, 32, 16, pattern(2));
    fake.announce(
        "f 1 1
",
    );
    until("the old size's frame", || {
        rig.peek().is_some_and(|f| f.seq == 2)
    });
    assert_eq!(rig.peek().map(|f| f.width), Some(32));
    rig.source.take();

    fake.writer.frame_at(2, 48, 24, pattern(3));
    fake.announce(
        "f 2 0
",
    );
    until("the new size's frame", || {
        rig.peek().is_some_and(|f| f.seq == 3)
    });
    assert_eq!(rig.peek().map(|f| (f.width, f.height)), Some((48, 24)));
    rig.source.take();

    rig.source.resize([64, 32]);
    assert_eq!(
        next_said(&fake)["size"],
        serde_json::json!({ "width": 64, "height": 32 })
    );
    fake.writer.frame_at(3, 32, 16, pattern(4));
    fake.announce(
        "f 3 1
",
    );
    settle();
    assert_eq!(
        rig.peek().map(|f| f.seq),
        Some(3),
        "a stale size isn't shown"
    );

    assert_eq!(
        rig.host.starts.lock().unwrap().len(),
        1,
        "never started again"
    );
    rig.finish();
}

#[test]
fn a_box_past_the_ceiling_is_drawn_at_its_shape_inside_it() {
    assert_eq!(held_to([128, 32], [64, 32]), [64, 16]);
    assert_eq!(held_to([40, 20], [64, 32]), [40, 20]);
    assert_eq!(held_to([64, 128], [64, 32]), [16, 32]);

    let rig = Rig::resizing((64, 32), [32, 16], false);
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);

    rig.source.resize([256, 64]);
    assert_eq!(
        next_said(&fake)["size"],
        serde_json::json!({ "width": 64, "height": 16 })
    );
    rig.finish();
}

#[test]
fn a_renderer_that_doesnt_resize_keeps_its_size_and_hears_nothing() {
    let rig = Rig::new(slow());
    let mut fake = rig.session();
    until("running", || rig.source.status() == Status::Running);

    rig.source.resize([8, 8]);
    settle();
    assert!(
        fake.stdin.try_recv().is_err(),
        "no size line for a renderer that doesn't read one"
    );

    fake.writer.frame(0, pattern(1));
    fake.announce(
        "f 0 0
",
    );
    until("a frame", || rig.peek().is_some());
    assert_eq!(rig.peek().map(|f| (f.width, f.height)), Some(SIZE));

    fake.exit();
    let _next = rig.session();
    let starts = rig.host.starts.lock().unwrap().clone();
    assert_eq!(starts.len(), 2);
    assert_eq!(
        starts[1].0,
        [16, 16],
        "the want, held to what a renderer draws"
    );
    rig.finish();
}

#[test]
fn a_texture_frame_names_the_corner_it_drew() {
    let rig = Rig::resizing((64, 32), [32, 16], true);
    assert_eq!(rig.asked(), (64, 32), "the texture is made at the ceiling");
    rig.lend(Ok(()));
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);

    fake.announce(&rox_frames::sized_texture_announce(0, 32, 16));
    until("the texture frame", || rig.peek_texture().is_some());
    let Some(Picture::External {
        width,
        height,
        extent,
    }) = rig.source.take()
    else {
        panic!("a texture frame");
    };
    assert_eq!((width, height, extent), (32, 16, [64, 32]));

    fake.announce(
        "t 1
",
    );
    fake.announce(&rox_frames::sized_texture_announce(2, 16, 16));
    settle();
    assert_eq!(rig.source.shared.textures.load(Ordering::SeqCst), 1);
    rig.finish();
}

#[test]
fn a_setting_goes_on_a_line_and_a_restart_one_starts_it_again() {
    let declared = serde_json::json!([
        {
            "key": "look", "type": "enum", "title": "Look",
            "choices": [{ "value": "ember", "label": "Ember" }, { "value": "ice", "label": "Ice" }]
        },
        { "key": "rate", "type": "number", "title": "Rate", "min": 10, "max": 60, "step": 10, "default": 60, "apply": "restart" }
    ]);
    let rig = Rig::configured(declared, serde_json::json!({ "look": "ice", "old": 1 }));
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);

    rig.source
        .configure(&serde_json::json!({ "look": "ember", "old": 1 }));
    assert_eq!(
        next_said(&fake),
        serde_json::json!({ "settings": { "look": "ember", "rate": 60 } }),
        "the whole set, the undeclared key left out"
    );

    rig.source
        .configure(&serde_json::json!({ "look": "lava", "old": 1 }));
    rig.source.configure(&serde_json::json!({ "look": "ice" }));
    assert_eq!(next_said(&fake)["settings"]["look"], "ice");

    rig.source
        .configure(&serde_json::json!({ "look": "ember", "rate": 30 }));
    let _again = rig.session();
    let starts = rig.host.starts.lock().unwrap().clone();
    assert_eq!(starts.len(), 2, "a restart setting starts it again");
    assert_eq!(starts[1].1["rate"], 30);
    assert_eq!(rig.exits(), 0, "and that isn't counted as an exit");
    rig.finish();
}

fn external(width: u32, height: u32) -> Picture {
    Picture::External {
        width,
        height,
        extent: [1920, 1080],
    }
}

#[test]
fn a_new_size_on_the_texture_waits_for_the_copy_then_a_frame_at_it() {
    let mut holding = None;
    let now = Instant::now();
    let (old, new) = ([960, 540], [1920, 1072]);
    let shown = external(960, 540);
    let step = |holding: &mut Option<Holding>, sent, picture: &Picture, kept| {
        hold_step(
            holding,
            (Some(sent), new),
            Some(picture),
            true,
            || kept,
            now,
        )
    };

    assert_eq!(step(&mut holding, old, &shown, Kept::Waiting), Step::Wait);
    assert_eq!(
        holding.as_ref().map(|h| h.size),
        Some(old),
        "the copy is the frame on show"
    );
    assert_eq!(step(&mut holding, old, &shown, Kept::Copying), Step::Wait);
    assert_eq!(step(&mut holding, old, &shown, Kept::Landed), Step::Tell);

    assert_eq!(step(&mut holding, new, &shown, Kept::Landed), Step::Hold);
    assert!(holding.is_some());
    assert_eq!(
        step(&mut holding, new, &external(1920, 1072), Kept::Landed),
        Step::Hold
    );
    assert!(holding.is_none(), "a frame at the new size ends it");

    let at = hold_step(
        &mut holding,
        (Some(new), new),
        Some(&external(1920, 1072)),
        true,
        || Kept::Waiting,
        now,
    );
    assert_eq!(at, Step::Tell, "nothing new to hold");
    assert!(holding.is_none());
}

#[test]
fn a_new_size_goes_at_once_where_nothing_is_drawn_over() {
    let now = Instant::now();
    let sizes = (Some([960, 540]), [1920, 1072]);
    let frame = Picture::Frame(Frame {
        width: 960,
        height: 540,
        rgba8: Arc::new(vec![0; 960 * 540 * 4]),
        seq: 1,
    });
    let cases: [(Option<&Picture>, bool); 4] = [
        (Some(&frame), true),
        (Some(&external(960, 540)), false),
        (None, true),
        (Some(&external(960, 540)), true),
    ];

    for (i, (picture, resizes)) in cases.into_iter().enumerate() {
        let mut holding = None;
        let kept = if i == 3 { Kept::Failed } else { Kept::Waiting };
        assert_eq!(
            hold_step(&mut holding, sizes, picture, resizes, || kept, now),
            Step::Tell,
            "case {i}"
        );
        assert!(holding.is_none(), "case {i}");
    }

    let mut holding = None;
    assert_eq!(
        hold_step(
            &mut holding,
            (None, [960, 540]),
            None,
            true,
            || Kept::Waiting,
            now
        ),
        Step::Tell,
        "the first size"
    );
}

#[test]
fn a_renderer_that_never_draws_the_new_size_is_shown_again() {
    let since = Instant::now();
    let mut holding = Some(Holding {
        size: [960, 540],
        since,
        told: true,
    });
    let sizes = (Some([1920, 1072]), [1920, 1072]);
    let old = external(960, 540);

    let soon = since + Duration::from_millis(500);
    assert_eq!(
        hold_step(&mut holding, sizes, Some(&old), true, || Kept::Landed, soon),
        Step::Hold
    );
    assert!(holding.is_some());
    assert_eq!(
        hold_step(
            &mut holding,
            sizes,
            Some(&old),
            true,
            || Kept::Landed,
            since + HOLD_MAX
        ),
        Step::Hold
    );
    assert!(holding.is_none());
}

#[test]
fn a_follow_size_is_the_room_times_the_scale_in_steps() {
    let ceiling = [3840, 2160];
    assert_eq!(follow_size([1000., 563.], 100, ceiling), [1008, 560]);
    assert_eq!(follow_size([1000., 563.], 50, ceiling), [496, 288]);
    assert_eq!(follow_size([1000., 563.], 200, ceiling), [2000, 1120]);
    assert_eq!(
        follow_size([4., 3.], 100, ceiling),
        [16, 16],
        "the smallest"
    );

    assert_eq!(follow_size([3000., 1000.], 200, ceiling), [3840, 1280]);
    assert_eq!(follow_size([1920., 1080.], 100, [960, 540]), [960, 540]);
}

#[test]
fn fit_contains_covers_or_stretches() {
    let close = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4);

    let contain = fit_box(ImageFit::Contain, [1280, 720], [400., 400.]);
    assert!(
        close(contain.rect, [0., 0.21875, 1., 0.5625]),
        "{:?}",
        contain.rect
    );
    assert_eq!(contain.crop, WHOLE);

    let cover = fit_box(ImageFit::Cover, [1280, 720], [400., 400.]);
    assert_eq!(cover.rect, WHOLE_BOX);
    assert!((cover.crop.size.width - 0.5625).abs() < 1e-4);
    assert!((cover.crop.origin.x - 0.21875).abs() < 1e-4);

    let stretch = fit_box(ImageFit::Stretch, [1280, 720], [400., 400.]);
    assert_eq!((stretch.rect, stretch.crop), (WHOLE_BOX, WHOLE));

    assert_eq!(contain.surface([0.5, 0.5]), Some([0.5, 0.5]));
    assert_eq!(contain.surface([0.5, 0.1]), None, "over the top band");
    let [x, y] = cover.surface([0., 1.]).unwrap();
    assert!((x - 0.21875).abs() < 1e-4 && y == 1.);
}

#[test]
fn the_newest_announce_wins() {
    let rig = Rig::new(slow());
    let mut fake = rig.session();

    fake.writer.frame(1, pattern(1));
    fake.writer.frame(2, pattern(2));
    fake.announce("f 1 1\nf 2 0\n");

    until("a frame", || rig.peek().is_some());
    settle();

    let frame = rig.peek().unwrap();
    assert_eq!(rig.copies(), 1, "the older announce got no copy");
    assert_eq!(frame.seq, 1);
    assert!(frame.rgba8.iter().all(|&b| b == 2), "frame 2's pixels");

    rig.finish();
}

#[test]
fn an_announce_ended_crlf_is_taken() {
    let rig = Rig::new(slow());
    let mut fake = rig.session();

    // What a text-mode stdout on Windows writes for "f 0 1\n".
    fake.writer.frame(0, pattern(1));
    fake.writer.frame(1, pattern(2));
    fake.announce("f 0 1\r\n");

    until("a frame", || rig.peek().is_some());

    let frame = rig.peek().unwrap();
    assert!(frame.rgba8.iter().all(|&b| b == 2), "slot 1's pixels");

    rig.finish();
}

#[test]
fn no_copy_is_made_until_the_last_is_taken() {
    let rig = Rig::new(slow());
    let mut fake = rig.session();

    fake.writer.frame(0, pattern(10));
    fake.announce("f 0 0\n");
    until("the first frame", || rig.peek().is_some());

    fake.writer.frame(1, pattern(11));
    fake.announce("f 1 1\n");
    settle();
    assert_eq!(rig.copies(), 1, "nothing took the first, so no second copy");
    assert_eq!(rig.peek().map(|f| f.seq), Some(1));

    let Some(Picture::Frame(first)) = rig.source.take() else {
        panic!("a frame");
    };
    assert_eq!(first.seq, 1);

    until("the second frame", || {
        rig.peek().is_some_and(|f| f.seq == 2)
    });
    assert_eq!(rig.copies(), 2);
    assert!(rig.peek().unwrap().rgba8.iter().all(|&b| b == 11));

    rig.finish();
}

#[test]
fn a_torn_frame_is_dropped() {
    let rig = Rig::new(slow());
    let mut fake = rig.session();
    let torn = || rig.source.shared.torn.load(Ordering::SeqCst);

    let stdout = fake.stdout.clone();
    fake.writer.frame(0, |pixels| {
        pixels.fill(7);
        if let Some(out) = stdout.lock().unwrap().as_mut() {
            out.write_all(b"f 0 0\n").unwrap();
        }
        until("the copy to start", || torn() == 1);
    });

    settle();
    assert_eq!(rig.peek().map(|f| f.seq), None, "nothing torn is published");
    assert_eq!(rig.exits(), 0, "a torn copy isn't a lie");

    fake.announce("f 0 0\n");
    until("the frame", || rig.peek().is_some());
    assert!(rig.peek().unwrap().rgba8.iter().all(|&b| b == 7));

    rig.finish();
}

#[test]
fn the_counts_follow_announces_frames_shown_and_refusals() {
    let rig = Rig::new(slow());
    let mut fake = rig.session();
    assert_eq!(rig.source.counts(), Counts::default());

    fake.writer.frame(0, pattern(1));
    fake.announce("f 0 0\n");
    until("a frame", || rig.peek().is_some());
    assert!(rig.source.take().is_some());

    // Slot 1 was never written, so its announce is refused.
    fake.announce("f 3 1\n");
    until("the refusal", || rig.source.counts().refused == 1);

    // Both are counted though only the newer is copied, and slot 0 holds the frame already shown.
    let before = rig.copies();
    fake.announce("not an announce\nf 0 0\nf 0 0\n");
    until("the copy", || rig.copies() > before);
    settle();

    assert_eq!(
        rig.source.counts(),
        Counts {
            announced: 4,
            shown: 1,
            torn: 0,
            refused: 1,
        }
    );

    rig.finish();
}

#[test]
fn a_run_of_refused_frames_stops_it() {
    let rig = Rig::new(Limits {
        refused_run: 5,
        ..slow()
    });
    let fake = rig.session();

    for _ in 0..5 {
        let before = rig.copies();
        fake.announce("f 3 1\n");
        until("the copy", || rig.copies() > before);
    }

    until("the exit", || rig.exits() == 1);
    assert!(
        fake.stdout.lock().unwrap().is_none(),
        "the session was stopped"
    );

    let _again = rig.session();
    assert_eq!(rig.peek().map(|f| f.seq), None);

    rig.finish();
}

#[test]
fn a_flood_stops_it() {
    let rig = Rig::new(Limits {
        flood_lines: 20,
        flood_span: Duration::from_millis(50),
        ..slow()
    });
    let fake = rig.session();

    let stdout = fake.stdout.clone();
    let flooding = std::thread::spawn(move || {
        loop {
            let mut out = stdout.lock().unwrap();
            let Some(pipe) = out.as_mut() else { return };
            if pipe.write_all(b"junk\n").is_err() {
                return;
            }
        }
    });

    until("the exit", || rig.exits() == 1);
    flooding.join().unwrap();
    assert_eq!(rig.copies(), 0);

    let _again = rig.session();
    rig.finish();
}

#[test]
fn an_exit_keeps_the_last_frame() {
    let rig = Rig::new(slow());
    *rig.host.due.lock().unwrap() = Some(Duration::from_secs(60));
    let mut fake = rig.session();

    fake.writer.frame(0, pattern(5));
    fake.announce("f 0 0\n");
    until("a frame", || rig.peek().is_some());
    assert!(rig.source.take().is_some());

    fake.exit();
    until("the exit", || rig.exits() == 1);
    settle();
    assert!(
        rig.source.take().is_some(),
        "the last frame shows through the wait"
    );
    assert!(
        rig.sessions.try_recv().is_err(),
        "no restart before it's due"
    );
    rig.finish();

    let rig = Rig::new(slow());
    *rig.host.due.lock().unwrap() = None;
    let mut fake = rig.session();

    fake.writer.frame(0, pattern(5));
    fake.announce("f 0 0\n");
    until("a frame", || rig.peek().is_some());

    fake.exit();
    until("the exit", || rig.exits() == 1);
    until("the frame to go", || rig.peek().is_none());
    rig.finish();
}

#[test]
fn pause_stops_the_reading() {
    let rig = Rig::new(slow());
    let mut fake = rig.session();

    rig.source.hold();
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));

    fake.writer.frame(0, pattern(9));
    fake.announce("f 0 0\n");
    settle();
    assert_eq!(rig.copies(), 0, "a paused target copies nothing");
    assert!(rig.peek().is_none());

    rig.source.take();
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
    until("the frame", || rig.peek().is_some());

    rig.finish();
}

#[test]
fn resting_for_the_music_pauses_and_keeps_the_last_frame() {
    let rig = Rig::new(slow());
    let mut fake = rig.session();

    fake.writer.frame(0, pattern(4));
    fake.announce("f 0 0\n");
    until("a frame", || rig.peek().is_some());
    assert!(rig.source.take().is_some());

    rig.source.rest(true);
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));
    assert_eq!(rig.source.status(), Status::Resting);

    fake.writer.frame(1, pattern(8));
    fake.announce("f 1 1\n");
    settle();
    let held = match rig.source.take() {
        Some(Picture::Frame(frame)) => frame.rgba8[0],
        _ => panic!("a resting target still paints its last frame"),
    };
    assert_eq!(held, 4);
    assert_eq!(rig.copies(), 1, "nothing new is copied while it rests");
    assert!(fake.stdin.try_recv().is_err(), "and nothing is sent");

    rig.source.rest(false);
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
    until("the new frame", || {
        rig.peek().is_some_and(|frame| frame.rgba8[0] == 8)
    });
    assert_eq!(rig.source.status(), Status::Running);

    rig.finish();
}

#[test]
fn a_target_going_to_rest_hears_playback_stopped_first() {
    let rig = Rig::new(slow());
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);

    let pool = r#"{"pool":[{"id":1,"name":"level"}]}"#;
    let stopped = r#"{"signals":[0.0],"time":4.0,"playing":false}"#;
    rig.source.feed(&Feed {
        playing: false,
        ..feed(pool, stopped)
    });
    rig.source.rest(true);

    assert_eq!(fake.told().as_deref(), Some(pool));
    assert_eq!(fake.told().as_deref(), Some(stopped));
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));

    rig.finish();
}

#[test]
fn a_pool_changed_during_a_pause_goes_on_the_resume() {
    let rig = Rig::new(slow());
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);

    let before = r#"{"pool":[{"id":1,"name":"Bass"}]}"#;
    let after = r#"{"pool":[{"id":1,"name":"Bass"},{"id":2,"name":"level"}]}"#;
    let signals = r#"{"signals":[0.1],"time":0.0,"playing":true}"#;
    rig.source.feed(&feed(before, signals));
    assert_eq!(fake.told().as_deref(), Some(before));
    assert_eq!(fake.told().as_deref(), Some(signals));

    rig.source.rest(true);
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));
    rig.source.feed(&feed(after, signals));
    settle();
    assert!(fake.stdin.try_recv().is_err());

    rig.source.rest(false);
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
    rig.source.feed(&feed(after, signals));
    assert_eq!(fake.told().as_deref(), Some(after));
    assert_eq!(fake.told().as_deref(), Some(signals));

    rig.finish();
}

#[test]
fn a_rest_and_a_hide_each_keep_it_paused() {
    let rig = Rig::new(slow());
    let fake = rig.session();

    rig.source.rest(true);
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));
    rig.source.hold();
    assert_eq!(rig.source.status(), Status::Paused, "unseen reads first");

    rig.source.rest(false);
    settle();
    assert!(fake.stdin.try_recv().is_err());

    rig.source.rest(true);
    rig.source.take();
    settle();
    assert!(fake.stdin.try_recv().is_err());
    assert_eq!(rig.source.status(), Status::Resting);

    rig.source.rest(false);
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
    settle();
    assert!(fake.stdin.try_recv().is_err());

    rig.finish();
}

#[test]
fn a_paused_sessions_reader_goes_when_it_ends() {
    let rig = Rig::new(slow());
    *rig.host.due.lock().unwrap() = None;
    let fake = rig.session();

    rig.source.hold();
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));

    fake.exit();
    until("the exit", || rig.exits() == 1);
    until("the reader", || rig.source.shared.lock().read_done >= 1);
    rig.finish();
}

#[test]
fn an_untaken_frame_pauses_it() {
    let rig = Rig::new(Limits {
        idle: Duration::from_millis(50),
        ..LIMITS
    });
    let mut fake = rig.session();

    fake.writer.frame(0, pattern(1));
    fake.announce("f 0 0\n");

    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));

    rig.source.take();
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
    rig.finish();
}

#[test]
fn the_flood_rule_needs_spans_in_a_row() {
    let limits = Limits {
        flood_lines: 3,
        flood_span: Duration::from_secs(1),
        flood_spans: 2,
        ..LIMITS
    };
    let start = Instant::now();
    let at = |ms: u64| start + Duration::from_millis(ms);

    let mut rate = Rate::new(limits);
    for ms in [0, 1, 2, 3, 2500, 2501, 2502] {
        assert!(!rate.note(at(ms)), "{ms}");
    }

    let mut rate = Rate::new(limits);
    for ms in [0, 1, 2, 3, 1000, 1001, 1002] {
        assert!(!rate.note(at(ms)), "{ms}");
    }
    assert!(rate.note(at(1003)));
}

#[test]
fn the_status_line_follows_the_session() {
    let rig = Rig::new(slow());
    let status = || rig.source.status();
    let fake = rig.session();

    until("running", || status() == Status::Running);

    rig.source.hold();
    assert_eq!(status(), Status::Paused, "held this frame");
    rig.source.take();
    assert_eq!(status(), Status::Running);

    *rig.host.due.lock().unwrap() = None;
    fake.exit();
    until("stopped", || {
        status() == Status::Stopped(Some(Refused::Stopped))
    });

    rig.source.start_again();
    let _again = rig.session();
    until("running again", || status() == Status::Running);
    assert_eq!(rig.host.forgiven.load(Ordering::SeqCst), 1);

    rig.finish();
}

#[test]
fn a_refusal_stays_on_the_status_line_until_it_starts() {
    let rig = Rig::refusing(slow(), Some(Refused::NotApproved));
    let status = || rig.source.status();

    until("the refusal", || {
        status() == Status::Stopped(Some(Refused::NotApproved))
    });
    assert!(rig.sessions.try_recv().is_err());

    *rig.host.refuse.lock().unwrap() = None;
    rig.source.shared.lock().retry = true;
    rig.source.shared.wake.notify_all();

    let _fake = rig.session();
    until("running", || status() == Status::Running);
    rig.finish();
}

#[test]
fn a_failed_start_says_why_while_it_waits() {
    let rig = Rig::refusing(slow(), Some(Refused::Start("no python3".into())));
    *rig.host.due.lock().unwrap() = Some(Duration::from_secs(60));

    until("the reason", || {
        rig.source.status() == Status::Starting(Some("no python3".into()))
    });
    rig.finish();
}

fn feed(pool: &str, signals: &str) -> Feed {
    Feed {
        pool: format!("{pool}\n"),
        signals: Some(format!("{signals}\n")),
        playing: true,
        palette: None,
        cover: None,
        tempo: None,
        tags: None,
    }
}

fn full_feed(palette: &str, cover: CoverAsk) -> Feed {
    Feed {
        pool: "{\"pool\":[]}\n".into(),
        signals: Some("{\"signals\":[],\"time\":0.0}\n".into()),
        playing: true,
        palette: Some(format!("{palette}\n")),
        cover: Some(cover),
        tempo: None,
        tags: None,
    }
}

fn drain(out: &mut Outbox, now: Instant) -> Vec<String> {
    std::iter::from_fn(|| out.next(now).ok())
        .map(|line| line.trim_end().to_string())
        .collect()
}

#[test]
fn moves_coalesce_and_presses_dont() {
    let mut out = Outbox::default();
    let start = Instant::now();

    for x in [0.1, 0.2, 0.3] {
        out.point(Pointer::Move([x, 0.5]));
    }
    out.point(Pointer::Down([0.3, 0.5], "left"));
    out.point(Pointer::Up([0.3, 0.5], "left"));
    out.point(Pointer::Down([0.3, 0.5], "left"));
    out.point(Pointer::Up([0.3, 0.5], "left"));
    out.point(Pointer::Move([0.4, 0.5]));
    out.point(Pointer::Move([0.5, 0.5]));

    assert_eq!(
        drain(&mut out, start),
        [
            r#"{"pointer":{"kind":"move","x":0.3,"y":0.5}}"#,
            r#"{"pointer":{"kind":"down","x":0.3,"y":0.5,"button":"left"}}"#,
            r#"{"pointer":{"kind":"up","x":0.3,"y":0.5,"button":"left"}}"#,
            r#"{"pointer":{"kind":"down","x":0.3,"y":0.5,"button":"left"}}"#,
            r#"{"pointer":{"kind":"up","x":0.3,"y":0.5,"button":"left"}}"#,
        ],
        "a press keeps its place between the moves around it"
    );

    assert_eq!(out.next(start), Err(Some(start + MOVE_GAP)));
    out.point(Pointer::Move([0.6, 0.5]));
    assert_eq!(
        drain(&mut out, start + MOVE_GAP),
        [r#"{"pointer":{"kind":"move","x":0.6,"y":0.5}}"#]
    );

    let later = start + MOVE_GAP;
    out.point(Pointer::Move([0.8, 0.5]));
    out.point(Pointer::Leave);
    assert_eq!(
        drain(&mut out, later),
        [
            r#"{"pointer":{"kind":"move","x":0.8,"y":0.5}}"#,
            r#"{"pointer":{"kind":"leave"}}"#,
        ]
    );
}

#[test]
fn the_corners_go_once_per_change_and_a_square_window_names_none() {
    let mut out = Outbox::default();
    let now = Instant::now();

    out.name_corners(Corners::new([0.; 4]));
    assert!(drain(&mut out, now).is_empty());

    let round = Corners::new([11.04, 11., 0., 0.]);
    out.name_corners(round);
    out.name_corners(round);
    assert_eq!(drain(&mut out, now), [r#"{"corners":[11.0,11.0,0.0,0.0]}"#]);

    out.restart(Wants::default());
    assert_eq!(
        drain(&mut out, now),
        [r#"{"corners":[11.0,11.0,0.0,0.0]}"#],
        "the next process hears them too"
    );

    out.name_corners(Corners::default());
    assert_eq!(drain(&mut out, now), [r#"{"corners":[0.0,0.0,0.0,0.0]}"#]);
    out.restart(Wants::default());
    assert!(drain(&mut out, now).is_empty());
}

#[test]
fn a_full_channel_drops_moves_first() {
    let mut out = Outbox::default();
    let press = |n: usize| Pointer::Down([n as f32 / 100., 0.], "left");

    for n in 0..POINTER_QUEUE {
        out.point(match n % 3 {
            0 => press(n),
            1 => Pointer::Scroll([0., 0.], [0., 1.]),
            _ => Pointer::Move([n as f32 / 100., 0.]),
        });
    }
    let moves = |out: &Outbox| {
        out.pointer
            .iter()
            .filter(|p| matches!(p, Pointer::Move(_)))
            .count()
    };
    let scrolls = |out: &Outbox| {
        out.pointer
            .iter()
            .filter(|p| matches!(p, Pointer::Scroll(..)))
            .count()
    };
    let (had_moves, had_scrolls) = (moves(&out), scrolls(&out));
    assert_eq!(out.pointer.len(), POINTER_QUEUE);

    for n in 0..had_moves {
        out.point(press(100 + n));
        assert_eq!(moves(&out), had_moves - n - 1);
        assert_eq!(scrolls(&out), had_scrolls);
    }
    for n in 0..had_scrolls {
        out.point(press(200 + n));
        assert_eq!(scrolls(&out), had_scrolls - n - 1);
    }
    assert_eq!(out.pointer.len(), POINTER_QUEUE);
    assert!(
        out.pointer.iter().all(|p| p.keep() == 3),
        "only presses left"
    );

    let oldest = out.pointer[0];
    out.point(press(300));
    assert_eq!(out.pointer.len(), POINTER_QUEUE);
    assert_ne!(out.pointer[0], oldest);

    out.signals = Some("old".into());
    out.signals = Some("new".into());
    out.pointer.clear();
    assert_eq!(out.next(Instant::now()), Ok("new".to_string()));
    assert_eq!(out.next(Instant::now()), Err(None));
}

#[test]
fn nothing_is_sent_while_paused() {
    let rig = Rig::new(slow());
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);

    rig.source.hold();
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));

    rig.source
        .feed(&feed(r#"{"pool":[]}"#, r#"{"signals":[0.5],"time":1.0}"#));
    rig.source.point(Pointer::Down([0.5, 0.5], "left"));
    rig.source.point(Pointer::Move([0.5, 0.5]));
    settle();
    assert!(
        fake.stdin.try_recv().is_err(),
        "a paused target gets nothing"
    );

    rig.source.take();
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
    settle();
    assert!(
        fake.stdin.try_recv().is_err(),
        "what came in while paused is dropped"
    );

    rig.source
        .feed(&feed(r#"{"pool":[]}"#, r#"{"signals":[0.25],"time":2.0}"#));
    assert_eq!(fake.told().as_deref(), Some(r#"{"pool":[]}"#));
    assert_eq!(
        fake.told().as_deref(),
        Some(r#"{"signals":[0.25],"time":2.0}"#)
    );

    *rig.host.due.lock().unwrap() = None;
    fake.exit();
    until("stopped", || {
        rig.source.status() == Status::Stopped(Some(Refused::Stopped))
    });
    rig.source
        .feed(&feed(r#"{"pool":[]}"#, r#"{"signals":[1.0],"time":3.0}"#));
    rig.source.point(Pointer::Move([0.1, 0.1]));
    assert!(rig.source.shared.lock().out.pointer.is_empty());
    assert!(rig.source.shared.lock().out.signals.is_none());

    rig.finish();
}

#[test]
fn the_pool_is_named_once_and_again_when_it_changes() {
    let rig = Rig::new(slow());
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);

    let a = r#"{"pool":[{"id":1,"name":"Bass"}]}"#;
    let b = r#"{"pool":[{"id":1,"name":"Kick"}]}"#;

    rig.source.feed(&feed(a, r#"{"signals":[0.1],"time":0.0}"#));
    assert_eq!(fake.told().as_deref(), Some(a));
    assert_eq!(
        fake.told().as_deref(),
        Some(r#"{"signals":[0.1],"time":0.0}"#)
    );

    rig.source.feed(&feed(a, r#"{"signals":[0.2],"time":0.1}"#));
    assert_eq!(
        fake.told().as_deref(),
        Some(r#"{"signals":[0.2],"time":0.1}"#),
        "the same pool isn't named twice"
    );

    rig.source.feed(&feed(b, r#"{"signals":[0.3],"time":0.2}"#));
    assert_eq!(fake.told().as_deref(), Some(b));
    assert_eq!(
        fake.told().as_deref(),
        Some(r#"{"signals":[0.3],"time":0.2}"#)
    );

    fake.exit();
    let again = rig.session();
    until("running again", || rig.source.status() == Status::Running);
    rig.source.feed(&feed(b, r#"{"signals":[0.4],"time":0.3}"#));
    assert_eq!(again.told().as_deref(), Some(b));
    assert_eq!(
        again.told().as_deref(),
        Some(r#"{"signals":[0.4],"time":0.3}"#)
    );

    rig.finish();
}

#[test]
fn a_renderer_that_never_reads_holds_nothing_up() {
    let rig = Rig::new(slow());
    rig.host.stuck.store(true, Ordering::SeqCst);
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);

    let start = Instant::now();
    for n in 0..10_000 {
        let x = (n % 100) as f32 / 100.;
        rig.source
            .feed(&feed(r#"{"pool":[]}"#, r#"{"signals":[0.5],"time":1.0}"#));
        rig.source.point(Pointer::Move([x, x]));
        rig.source.point(Pointer::Down([x, x], "left"));
    }
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "queueing never waits on the renderer: {:?}",
        start.elapsed()
    );
    assert!(rig.source.shared.lock().out.pointer.len() <= POINTER_QUEUE);

    rig.host.stuck.store(false, Ordering::SeqCst);
    assert_eq!(fake.told().as_deref(), Some(r#"{"pool":[]}"#));
    let mut last = String::new();
    while let Some(line) = fake.told() {
        last = line;
        if last.starts_with(r#"{"signals""#) {
            break;
        }
    }
    assert_eq!(last, r#"{"signals":[0.5],"time":1.0}"#);

    rig.finish();
}

struct Trickle {
    got: Vec<u8>,
    calls: usize,
}

impl Run for Trickle {
    fn send(&mut self, bytes: &[u8]) -> Sent {
        self.calls += 1;
        if self.calls.is_multiple_of(2) {
            return Sent::Full;
        }

        let n = bytes.len().min(3);
        self.got.extend_from_slice(&bytes[..n]);
        Sent::Wrote(n)
    }

    fn exited(&self) -> bool {
        false
    }

    fn stopped(&self) -> bool {
        false
    }

    fn stop(&mut self) {}
}

#[test]
fn a_line_taken_in_part_is_finished_before_the_next() {
    let mut run = Trickle {
        got: Vec::new(),
        calls: 0,
    };
    let mut pipe = Pipe::default();

    for line in [
        "{\"pool\":[{\"id\":1,\"name\":\"Bass\"}]}\n",
        "{\"pause\":true}\n",
    ] {
        pipe.put(line.to_string());
        while let Sent::Full = pipe.flush(&mut run) {}
        assert!(!pipe.busy());
    }

    assert_eq!(
        String::from_utf8(run.got).unwrap(),
        "{\"pool\":[{\"id\":1,\"name\":\"Bass\"}]}\n{\"pause\":true}\n"
    );
}

fn stand_in(name: &str) -> u64 {
    let source = include_str!("../../../../../examples/renderers/standin.py");
    source
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{name} = ")))
        .and_then(|value| value.split_whitespace().next())
        .and_then(|value| value.parse().ok())
        .unwrap_or_else(|| panic!("standin.py has no {name}"))
}

#[test]
fn the_stand_in_holds_a_renderer_to_these_limits() {
    assert_eq!(stand_in("FLOOD_LINES"), u64::from(LIMITS.flood_lines));
    assert_eq!(
        stand_in("FLOOD_SPAN_MS"),
        LIMITS.flood_span.as_millis() as u64
    );
    assert_eq!(stand_in("FLOOD_SPANS"), u64::from(LIMITS.flood_spans));
    assert_eq!(stand_in("REFUSED_RUN"), u64::from(LIMITS.refused_run));
    assert_eq!(stand_in("MOVE_GAP_MS"), MOVE_GAP.as_millis() as u64);
    assert_eq!(stand_in("TAG_BYTES"), TAG_BYTES as u64);
}

#[test]
fn the_lines_say_only_what_the_card_names() {
    let named = Signal {
        id: 3,
        name: " Bass ".into(),
        ..Signal::default()
    };
    let level = Signal {
        id: 4,
        source: SignalSource::Level,
        ..Signal::default()
    };
    let long = Signal {
        id: 5,
        name: "x".repeat(NAME_MAX * 2),
        ..Signal::default()
    };
    let onset = Signal {
        id: 6,
        source: SignalSource::Onset {
            lo: 2000.4,
            hi: 99_999.,
        },
        smooth: 0.9,
        threshold: 0.5,
        ..Signal::default()
    };
    let total = Signal {
        id: 7,
        source: SignalSource::Aggregate { of: 3, rate: 2. },
        reset_on_track: true,
        ..Signal::default()
    };
    let beat = Signal {
        id: 8,
        source: SignalSource::Beat { lo: 30., hi: 120. },
        threshold: 0.4,
        ..Signal::default()
    };

    let track = Signal {
        id: 9,
        source: SignalSource::Track,
        ..Signal::default()
    };

    let pool = pool_line(&[named, level.clone(), long, onset, total, beat, track]);
    let read: serde_json::Value = serde_json::from_str(&pool).expect("json");

    assert_eq!(
        read["pool"][6],
        serde_json::json!({ "id": 9, "name": "track", "kind": "track" })
    );

    assert_eq!(
        read["pool"][0],
        serde_json::json!({ "id": 3, "name": "Bass", "kind": "band", "low": 30, "high": 120 })
    );
    assert_eq!(
        read["pool"][1],
        serde_json::json!({ "id": 4, "name": "level", "kind": "level" })
    );
    assert_eq!(
        read["pool"][2]["name"].as_str().map(str::len),
        Some(NAME_MAX)
    );
    assert_eq!(
        read["pool"][3],
        serde_json::json!({
            "id": 6, "name": "onset 2000-20000 Hz", "kind": "onset", "low": 2000, "high": 20000,
        }),
        "the band as the hub hears it, clamped to the spectrum"
    );
    assert_eq!(
        read["pool"][4],
        serde_json::json!({ "id": 7, "name": "total of 3", "kind": "aggregate" })
    );
    assert_eq!(
        read["pool"][5],
        serde_json::json!({
            "id": 8, "name": "beat 30-120 Hz", "kind": "beat", "low": 30, "high": 120,
        })
    );
    assert_eq!(pool.matches('\n').count(), 1, "one line");

    assert_eq!(
        Pointer::Scroll([0.25, 1.], [0., -1.]).line(),
        "{\"pointer\":{\"kind\":\"scroll\",\"x\":0.25,\"y\":1.0,\"dx\":0.0,\"dy\":-1.0}}\n"
    );
    assert_eq!(rounded(f64::NAN, 4), 0.);

    let hub = SignalHub::unfed(vec![level.clone()]);
    let line: serde_json::Value =
        serde_json::from_str(&signals_line(&[level], &hub, 61.23456, false)).expect("json");
    assert_eq!(
        line,
        serde_json::json!({ "signals": [0.0], "time": 61.235, "playing": false })
    );

    let mut out = Outbox::default();
    out.restart(Wants::default());
    out.name_pool("{\"pool\":[]}\n");
    out.name_palette(&palette_line(&Palette::default(), None, None));
    out.ask_cover(&CoverAsk::new(Some("a.flac".into()), None));
    assert_eq!(out.take_cover().map(|ask| ask.track), None);
    assert_eq!(
        drain(&mut out, Instant::now()),
        [r#"{"pool":[]}"#],
        "nothing new for a renderer that didn't ask"
    );
}

#[test]
fn a_renderer_that_asks_for_nothing_is_sent_nothing_new() {
    let rig = Rig::new(slow());
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);

    assert!(!fake.textured);
    assert_eq!(rig.source.shared.asked(), None);
    assert!(matches!(rig.source.shared.lock().lend, Lend::Idle));

    let ask = CoverAsk::new(Some("never-sent.flac".into()), None);
    rig.source.feed(&full_feed(
        r##"{"palette":{"accent":"#ff0000"}}"##,
        ask.clone(),
    ));
    rig.source.cover(&ask);

    assert_eq!(fake.told().as_deref(), Some(r#"{"pool":[]}"#));
    assert_eq!(fake.told().as_deref(), Some(r#"{"signals":[],"time":0.0}"#));
    settle();
    assert!(fake.stdin.try_recv().is_err(), "no palette, no cover");

    rig.finish();
}

#[test]
fn a_texture_frame_is_shown_with_no_copy_and_one_wake() {
    let rig = Rig::gpu(slow());
    assert_eq!(rig.asked(), SIZE, "the target's own size");
    rig.lend(Ok(()));
    let fake = rig.session();
    assert!(fake.textured);
    until("running", || rig.source.status() == Status::Running);
    settle();

    for n in 0..3u64 {
        let before = rig.wakes();
        fake.announce(&rox_frames::texture_announce(n));
        until("the texture frame", || rig.peek_texture() == Some(n + 1));
        settle();

        assert_eq!(rig.wakes(), before + 1, "one wake for announce {n}");
        assert_eq!(rig.copies(), 0, "nothing copied");
        assert!(rig.source.take().is_some());
    }

    rig.finish();
}

#[test]
fn whichever_was_announced_last_paints() {
    let rig = Rig::gpu(slow());
    rig.lend(Ok(()));
    let mut fake = rig.session();

    fake.writer.frame(0, pattern(3));
    fake.announce("f 0 0\n");
    until("the slot frame", || rig.peek().is_some_and(|f| f.seq == 1));
    assert!(rig.source.take().is_some());

    fake.announce("t 1\n");
    until("the texture", || rig.peek_texture() == Some(1));
    assert!(rig.source.take().is_some());

    fake.writer.frame(1, pattern(4));
    fake.announce("f 1 1\n");
    until("the slot again", || rig.peek().is_some_and(|f| f.seq == 3));
    assert!(rig.peek().unwrap().rgba8.iter().all(|&b| b == 4));
    assert!(rig.source.take().is_some());

    fake.announce("f 1 1\nt 2\n");
    until("the texture again", || rig.peek_texture() == Some(2));
    assert_eq!(
        rig.copies(),
        2,
        "the slot behind the newer line got no copy"
    );

    rig.finish();
}

#[test]
fn a_texture_announce_from_a_renderer_lent_none_is_refused() {
    let rig = Rig::new(Limits {
        refused_run: 5,
        ..slow()
    });
    let fake = rig.session();
    assert!(!fake.textured);

    for n in 0..5 {
        fake.announce(&format!("t {n}\n"));
        settle();
    }

    until("the exit", || rig.exits() == 1);
    assert_eq!(rig.copies(), 0);
    assert!(rig.source.shared.lock().frame.is_none(), "nothing shown");

    let _again = rig.session();
    rig.finish();
}

#[test]
fn a_session_the_canvas_gives_no_texture_starts_on_shared_memory() {
    let rig = Rig::gpu(Limits {
        texture_wait: Duration::from_millis(100),
        refused_run: 1,
        ..slow()
    });

    let mut fake = rig.session();
    assert!(!fake.textured);
    fake.writer.frame(0, pattern(6));
    fake.announce("f 0 0\n");
    until("the slot frame", || rig.peek().is_some());

    assert!(rig.source.take().is_some());
    rig.lend(Ok(()));
    fake.announce("t 1\n");
    until("the exit", || rig.exits() == 1);
    let again = rig.session();
    assert!(again.textured, "made late, lent to the next session");

    rig.finish();
}

#[test]
fn a_window_that_cant_make_one_leaves_it_on_shared_memory() {
    let rig = Rig::gpu(slow());
    rig.lend(Err("unsupported"));

    let mut fake = rig.session();
    assert!(!fake.textured);
    fake.writer.frame(0, pattern(2));
    fake.announce("f 0 0\n");
    until("the slot frame", || rig.peek().is_some());

    fake.exit();
    let again = rig.session();
    assert!(!again.textured);
    assert_eq!(rig.source.shared.asked(), None);

    rig.finish();
}

#[test]
fn a_restart_is_lent_the_same_texture() {
    let rig = Rig::gpu(slow());
    rig.lend(Ok(()));

    for _ in 0..3 {
        let fake = rig.session();
        assert!(fake.textured);
        assert_eq!(rig.source.shared.asked(), None, "made once");
        fake.exit();
    }

    rig.finish();
}

#[test]
fn a_new_texture_for_another_size_drops_the_frame_the_old_one_held() {
    let rig = Rig::gpu(slow());
    rig.lend(Ok(()));
    let fake = rig.session();
    fake.announce("t 0\n");
    until("the texture frame", || rig.peek_texture().is_some());

    rig.source.take();
    rig.source.resize([32, 16]);
    fake.exit();
    assert_eq!(rig.asked(), (32, 16));
    assert!(
        rig.source.shared.lock().frame.is_none(),
        "nothing painted from it"
    );

    rig.lend(Ok(()));
    let again = rig.session();
    assert!(again.textured);
    again.announce("t 0\n");
    until("its first frame", || rig.peek_texture().is_some());

    rig.finish();
}

#[test]
fn a_stopped_target_gives_its_texture_back() {
    let rig = Rig::gpu(slow());
    *rig.host.due.lock().unwrap() = None;
    rig.lend(Ok(()));
    let fake = rig.session();
    assert!(fake.textured);

    fake.exit();
    until("stopped", || {
        rig.source.status() == Status::Stopped(Some(Refused::Stopped))
    });
    assert!(matches!(rig.source.shared.lock().lend, Lend::Idle));
    assert!(
        rig.source.shared.released(),
        "the canvas is told to free its own"
    );
    assert!(!rig.source.shared.released(), "once");

    rig.source.start_again();
    rig.lend(Ok(()));
    assert!(rig.session().textured);

    rig.finish();
}

#[test]
fn a_move_to_another_window_starts_again_with_a_new_texture() {
    let rig = Rig::gpu(slow());
    rig.lend(Ok(()));
    let fake = rig.session();
    assert!(fake.textured);
    fake.announce("t 0\n");
    until("the texture frame", || rig.peek_texture().is_some());

    rig.source.shared.lost();
    assert!(
        rig.source.shared.lock().frame.is_none(),
        "nothing to paint yet"
    );
    rig.lend(Ok(()));

    let again = rig.session();
    assert!(again.textured, "lent the one made in the new window");
    assert!(
        fake.stdout.lock().unwrap().is_none(),
        "the old session stopped"
    );
    assert_eq!(rig.exits(), 0, "rox's doing, not the renderer's");

    rig.finish();
}

#[test]
fn a_move_on_shared_memory_keeps_the_session() {
    let rig = Rig::new(slow());
    let mut fake = rig.session();
    assert!(!fake.textured);
    fake.writer.frame(0, pattern(3));
    fake.announce("f 0 0\n");
    until("the slot frame", || rig.peek().is_some());

    rig.source.shared.lost();
    assert!(rig.source.take().is_some(), "the frame from before");
    fake.writer.frame(1, pattern(4));
    fake.announce("f 1 1\n");
    until("the next frame", || rig.copies() == 2);

    assert!(
        rig.sessions.try_recv().is_err(),
        "no second session started"
    );
    assert!(fake.stdout.lock().unwrap().is_some(), "still running");
    assert_eq!(rig.exits(), 0);

    rig.finish();
}

#[test]
fn the_flood_rule_counts_texture_announces() {
    let rig = Rig::gpu(Limits {
        flood_lines: 20,
        flood_span: Duration::from_millis(50),
        ..slow()
    });
    rig.lend(Ok(()));
    let fake = rig.session();

    let stdout = fake.stdout.clone();
    let flooding = std::thread::spawn(move || {
        loop {
            let mut out = stdout.lock().unwrap();
            let Some(pipe) = out.as_mut() else { return };
            if pipe.write_all(b"t 1\n").is_err() {
                return;
            }
        }
    });

    until("the exit", || rig.exits() == 1);
    flooding.join().unwrap();

    let _again = rig.session();
    rig.finish();
}

#[test]
fn a_paused_texture_target_shows_nothing_new() {
    let rig = Rig::gpu(slow());
    rig.lend(Ok(()));
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);

    rig.source.hold();
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));
    fake.announce("t 0\n");
    settle();
    assert_eq!(
        rig.peek_texture(),
        None,
        "a paused target shows nothing new"
    );

    rig.source.take();
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
    until("the texture frame", || rig.peek_texture().is_some());

    rig.finish();
}

#[test]
fn the_palette_goes_once_per_change_and_never_while_paused() {
    let wants = Wants {
        palette: true,
        ..Wants::default()
    };
    let rig = Rig::granted(slow(), None, wants);
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);

    let red = r##"{"palette":{"accent":"#ff0000"}}"##;
    let blue = r##"{"palette":{"accent":"#0000ff"}}"##;
    let green = r##"{"palette":{"accent":"#00ff00"}}"##;
    let signals = r#"{"signals":[],"time":0.0}"#;

    rig.source.feed(&full_feed(red, CoverAsk::default()));
    assert_eq!(fake.told().as_deref(), Some(r#"{"pool":[]}"#));
    assert_eq!(fake.told().as_deref(), Some(red));
    assert_eq!(fake.told().as_deref(), Some(signals));

    rig.source.feed(&full_feed(red, CoverAsk::default()));
    assert_eq!(
        fake.told().as_deref(),
        Some(signals),
        "the same palette isn't sent twice"
    );

    rig.source.feed(&full_feed(blue, CoverAsk::default()));
    assert_eq!(fake.told().as_deref(), Some(blue));
    assert_eq!(fake.told().as_deref(), Some(signals));

    rig.source.hold();
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));
    rig.source.feed(&full_feed(red, CoverAsk::default()));
    settle();
    assert!(fake.stdin.try_recv().is_err(), "nothing while paused");

    rig.source.take();
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
    rig.source.feed(&full_feed(green, CoverAsk::default()));
    assert_eq!(fake.told().as_deref(), Some(green));
    assert_eq!(fake.told().as_deref(), Some(signals));
    settle();
    assert!(fake.stdin.try_recv().is_err());

    rig.finish();
}

fn playing(path: &str, bpm: Option<f32>) -> Tempo {
    Tempo {
        track: Some(TrackKey::from(PathBuf::from(path))),
        bpm,
    }
}

fn tempo_feed(tempo: Tempo) -> Feed {
    Feed {
        tempo: Some(tempo),
        ..full_feed("{}", CoverAsk::default())
    }
}

#[test]
fn the_tempo_line_holds_the_number_and_nothing_else() {
    let line: serde_json::Value =
        serde_json::from_str(&playing("/m/secret title.flac", Some(127.456)).line()).unwrap();
    assert_eq!(line, serde_json::json!({ "tempo": 127.46 }));

    let none: serde_json::Value =
        serde_json::from_str(&playing("/m/secret title.flac", None).line()).unwrap();
    assert_eq!(none, serde_json::json!({ "tempo": null }));
    assert_eq!(Tempo::default().line(), "{\"tempo\":null}\n");
}

#[test]
fn the_tempo_goes_with_the_spectrum_grant_alone() {
    let rig = Rig::new(slow());
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);

    let tempo = playing("/m/a.flac", Some(128.0));
    rig.source.feed(&tempo_feed(tempo.clone()));
    rig.source.tempo(&playing("/m/b.flac", Some(90.0)));
    assert_eq!(fake.told().as_deref(), Some(r#"{"pool":[]}"#));
    assert_eq!(fake.told().as_deref(), Some(r#"{"signals":[],"time":0.0}"#));
    settle();
    assert!(fake.stdin.try_recv().is_err(), "no tempo without the grant");
    rig.finish();

    let granted = Wants {
        tempo: true,
        ..Wants::default()
    };
    let rig = Rig::granted(slow(), None, granted);
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);

    rig.source.feed(&tempo_feed(tempo));
    assert_eq!(fake.told().as_deref(), Some(r#"{"pool":[]}"#));
    assert_eq!(fake.told().as_deref(), Some(r#"{"tempo":128.0}"#));
    assert_eq!(fake.told().as_deref(), Some(r#"{"signals":[],"time":0.0}"#));
    rig.finish();
}

#[test]
fn the_tempo_comes_at_the_start_on_a_new_track_and_once_it_is_known() {
    let wants = Wants {
        tempo: true,
        ..Wants::default()
    };
    let rig = Rig::granted(slow(), None, wants);
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);
    let signals = r#"{"signals":[],"time":0.0}"#;

    rig.source.feed(&tempo_feed(Tempo::default()));
    assert_eq!(fake.told().as_deref(), Some(r#"{"pool":[]}"#));
    assert_eq!(
        fake.told().as_deref(),
        Some(r#"{"tempo":null}"#),
        "nothing plays at the start"
    );
    assert_eq!(fake.told().as_deref(), Some(signals));

    rig.source.tempo(&playing("/m/a.flac", None));
    assert_eq!(
        fake.told().as_deref(),
        Some(r#"{"tempo":null}"#),
        "a track rox has no tempo for says so"
    );

    rig.source.tempo(&playing("/m/a.flac", None));
    rig.source.feed(&tempo_feed(playing("/m/a.flac", None)));
    assert_eq!(
        fake.told().as_deref(),
        Some(signals),
        "the same track and tempo aren't told twice"
    );

    rig.source
        .feed(&tempo_feed(playing("/m/a.flac", Some(174.0))));
    assert_eq!(
        fake.told().as_deref(),
        Some(r#"{"tempo":174.0}"#),
        "its analysis finished"
    );
    assert_eq!(fake.told().as_deref(), Some(signals));

    rig.source.tempo(&playing("/m/b.flac", Some(174.0)));
    assert_eq!(
        fake.told().as_deref(),
        Some(r#"{"tempo":174.0}"#),
        "a new track at the same tempo is told again"
    );

    rig.source.hold();
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));
    rig.source.tempo(&playing("/m/c.flac", Some(100.0)));
    settle();
    assert!(fake.stdin.try_recv().is_err(), "nothing while paused");

    rig.source.take();
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
    rig.source
        .feed(&tempo_feed(playing("/m/c.flac", Some(100.0))));
    assert_eq!(fake.told().as_deref(), Some(r#"{"tempo":100.0}"#));
    assert_eq!(fake.told().as_deref(), Some(signals));

    rig.finish();
}

#[test]
fn a_reading_follows_the_tempo_once_per_change() {
    let mut reading = Reading::default();
    assert!(reading.follow_tempo(&playing("/m/a.flac", Some(120.0))));
    assert!(!reading.follow_tempo(&playing("/m/a.flac", Some(120.0))));
    assert!(reading.follow_tempo(&playing("/m/a.flac", Some(121.0))));
    assert!(reading.follow_tempo(&playing("/m/b.flac", Some(121.0))));

    let hub = SignalHub::unfed(Vec::new());
    reading.read(&hub, true, || 0.0, "{}".into());
    assert_eq!(
        reading.feed().and_then(|feed| feed.tempo.clone()),
        Some(playing("/m/b.flac", Some(121.0)))
    );
}

fn stored(title: &str) -> rox_library::track_row::StoredTrack {
    rox_library::track_row::StoredTrack {
        id: 41,
        source: "local".into(),
        path: "/home/someone/Music/Marrow Vale/03 lanterns.flac".into(),
        title: title.into(),
        artist: "Marrow Vale".into(),
        album_artist: "Marrow Vale & Friends".into(),
        album: "Low Tide Almanac".into(),
        genre: "Ambient".into(),
        year: 2019,
        month: 4,
        day: 0,
        disc_no: 2,
        track_no: 3,
        duration_ms: 241_500,
        comment: "ripped at home".into(),
        composer: "A. Person".into(),
        remote_url: "https://example.org/stream/41".into(),
        rating: 5,
        plays: 12,
        ..Default::default()
    }
}

fn tagged(path: &str, title: &str) -> Tags {
    let key = TrackKey::from(PathBuf::from(path));
    Tags::of(key, Some(&stored(title)), None)
}

fn tags_feed(tags: Tags) -> Feed {
    Feed {
        tags: Some(tags),
        ..full_feed("{}", CoverAsk::default())
    }
}

#[test]
fn the_tags_line_holds_the_tags_and_nothing_that_finds_the_file() {
    let line = tagged(
        "/home/someone/Music/03 lanterns.flac",
        "Lanterns Over Kettle Bay",
    )
    .line();
    let read: serde_json::Value = serde_json::from_str(&line).unwrap();

    assert_eq!(
        read,
        serde_json::json!({ "tags": {
            "title": "Lanterns Over Kettle Bay",
            "artist": "Marrow Vale",
            "album": "Low Tide Almanac",
            "album_artist": "Marrow Vale & Friends",
            "genre": "Ambient",
            "date": "2019-04",
            "year": 2019,
            "disc_no": 2,
            "track_no": 3,
            "duration_ms": 241_500,
        }})
    );
    for kept in [
        "home",
        "someone",
        "lanterns.flac",
        "local",
        "example.org",
        "ripped",
    ] {
        assert!(!line.contains(kept), "{kept} in {line}");
    }
}

#[test]
fn nothing_playing_and_a_track_rox_knows_nothing_of_are_the_same_shape() {
    assert_eq!(Tags::default().line(), "{\"tags\":{}}\n");

    let unknown = Tags::of(
        TrackKey::from(PathBuf::from("/m/an untagged file.flac")),
        None,
        None,
    );
    assert_eq!(
        unknown.line(),
        "{\"tags\":{}}\n",
        "never the file's name in place of a title"
    );

    let bare = rox_library::track_row::StoredTrack {
        title: "Only a Title".into(),
        ..Default::default()
    };
    let only = Tags::of(
        TrackKey::from(PathBuf::from("/m/a.flac")),
        Some(&bare),
        None,
    );
    assert_eq!(only.line(), "{\"tags\":{\"title\":\"Only a Title\"}}\n");
}

#[test]
fn a_streams_live_title_reads_as_the_socket_reads_it() {
    let station = rox_library::track_row::StoredTrack {
        title: "Harbour Radio".into(),
        genre: "Jazz".into(),
        duration_ms: 1_000,
        ..Default::default()
    };
    let live = rox_playback::IcyTitle {
        artist: "Ola Brine".into(),
        title: "Salt Hours".into(),
    };
    let tags = Tags::of(
        TrackKey::from(PathBuf::from("https://example.org/live")),
        Some(&station),
        Some(&live),
    );

    let read: serde_json::Value = serde_json::from_str(&tags.line()).unwrap();
    assert_eq!(
        read,
        serde_json::json!({ "tags": {
            "title": "Salt Hours",
            "artist": "Ola Brine",
            "album": "Harbour Radio",
            "genre": "Jazz",
        }})
    );
}

#[test]
fn a_hostile_title_stays_one_line_of_data_and_is_cut_at_a_character() {
    let hostile = "a\"},\"pause\":true}\n{\"pause\":true\r\u{0}\u{7}\u{1b}[2J\t\u{7f}end";
    let line = tagged("/m/a.flac", hostile).line();

    assert_eq!(line.matches('\n').count(), 1, "{line}");
    assert!(line.ends_with('\n'));
    let read: serde_json::Value = serde_json::from_str(&line).unwrap();
    let title = read["tags"]["title"].as_str().unwrap();
    assert_eq!(title, "a\"},\"pause\":true} {\"pause\":true [2J end");
    assert!(read.get("pause").is_none());
    assert!(!title.chars().any(char::is_control), "{title:?}");

    let long = "\u{1f30a}".repeat(1000);
    let read: serde_json::Value = serde_json::from_str(&tagged("/m/a.flac", &long).line()).unwrap();
    let title = read["tags"]["title"].as_str().unwrap();
    assert!(title.len() <= TAG_BYTES, "{}", title.len());
    assert!(title.ends_with("..."), "{title}");
    assert!(
        title
            .trim_end_matches("...")
            .chars()
            .all(|c| c == '\u{1f30a}')
    );
}

#[test]
fn the_longest_tags_line_fits_in_four_kilobytes() {
    let worst = "\"\\".repeat(TAG_BYTES);
    let row = rox_library::track_row::StoredTrack {
        title: worst.clone(),
        artist: worst.clone(),
        album: worst.clone(),
        album_artist: worst.clone(),
        genre: worst,
        year: u16::MAX,
        month: 12,
        day: 31,
        disc_no: u16::MAX,
        track_no: u16::MAX,
        duration_ms: u32::MAX,
        ..Default::default()
    };
    let line = Tags::of(TrackKey::from(PathBuf::from("/m/a.flac")), Some(&row), None).line();

    assert!(line.len() <= 4096, "{}", line.len());
}

#[test]
fn the_tags_go_with_their_grant_alone() {
    let rig = Rig::new(slow());
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);

    let tags = tagged("/m/a.flac", "Lanterns Over Kettle Bay");
    rig.source.feed(&tags_feed(tags.clone()));
    rig.source.tags(&tagged("/m/b.flac", "Second Light"));
    assert_eq!(fake.told().as_deref(), Some(r#"{"pool":[]}"#));
    assert_eq!(fake.told().as_deref(), Some(r#"{"signals":[],"time":0.0}"#));
    settle();
    assert!(fake.stdin.try_recv().is_err(), "no tags without the grant");
    rig.finish();

    let granted = Wants {
        tags: true,
        ..Wants::default()
    };
    let rig = Rig::granted(slow(), None, granted);
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);

    rig.source.feed(&tags_feed(tags.clone()));
    assert_eq!(fake.told().as_deref(), Some(r#"{"pool":[]}"#));
    assert_eq!(
        fake.told().as_deref(),
        Some(tags.line().trim_end()),
        "the session's start"
    );
    assert_eq!(fake.told().as_deref(), Some(r#"{"signals":[],"time":0.0}"#));
    rig.finish();
}

#[test]
fn the_tags_come_on_a_new_track_on_an_edit_and_wait_out_a_pause() {
    let wants = Wants {
        tags: true,
        ..Wants::default()
    };
    let rig = Rig::granted(slow(), None, wants);
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);
    let signals = r#"{"signals":[],"time":0.0}"#;

    rig.source.feed(&tags_feed(Tags::default()));
    assert_eq!(fake.told().as_deref(), Some(r#"{"pool":[]}"#));
    assert_eq!(
        fake.told().as_deref(),
        Some(r#"{"tags":{}}"#),
        "nothing plays at the start"
    );
    assert_eq!(fake.told().as_deref(), Some(signals));

    let first = tagged("/m/a.flac", "Lanterns Over Kettle Bay");
    rig.source.tags(&first);
    assert_eq!(fake.told().as_deref(), Some(first.line().trim_end()));

    rig.source.tags(&first);
    rig.source.feed(&tags_feed(first.clone()));
    assert_eq!(
        fake.told().as_deref(),
        Some(signals),
        "the same track and tags aren't told twice"
    );

    let edited = tagged("/m/a.flac", "Lanterns Over Kettle Bay (Live)");
    rig.source.tags(&edited);
    assert_eq!(
        fake.told().as_deref(),
        Some(edited.line().trim_end()),
        "its tags were rewritten"
    );

    let again = tagged("/m/b.flac", "Lanterns Over Kettle Bay (Live)");
    rig.source.tags(&again);
    assert_eq!(
        fake.told().as_deref(),
        Some(again.line().trim_end()),
        "a new track with the same tags is told again"
    );

    rig.source.hold();
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));
    rig.source.tags(&Tags::default());
    settle();
    assert!(fake.stdin.try_recv().is_err(), "nothing while paused");

    rig.source.take();
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
    rig.source.feed(&tags_feed(Tags::default()));
    assert_eq!(fake.told().as_deref(), Some(r#"{"tags":{}}"#));
    assert_eq!(fake.told().as_deref(), Some(signals));

    rig.finish();
}

#[test]
fn a_reading_follows_the_tags_once_per_change() {
    let mut reading = Reading::default();
    assert!(reading.follow_tags(&tagged("/m/a.flac", "One")));
    assert!(!reading.follow_tags(&tagged("/m/a.flac", "One")));
    assert!(reading.follow_tags(&tagged("/m/a.flac", "Two")));
    assert!(reading.follow_tags(&Tags::default()));

    let hub = SignalHub::unfed(Vec::new());
    reading.read(&hub, true, || 0.0, "{}".into());
    assert_eq!(
        reading.feed().and_then(|feed| feed.tags.clone()),
        Some(Tags::default())
    );
}

fn store_with(tmp: &tempfile::TempDir, key: &str, width: u32, height: u32, rgba: [u8; 4]) -> Store {
    let dir = tmp
        .path()
        .join(format!("rox-target-cover-{key}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let conn = rox_library::thumbs::open(&dir.join("thumbs.db")).unwrap();

    let picture = image::RgbaImage::from_pixel(width, height, image::Rgba(rgba));
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(picture)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    rox_library::thumbs::store_bytes(&conn, png.get_ref(), key).unwrap();

    Arc::new(Mutex::new(conn))
}

fn pixel(square: &[u8], x: u32, y: u32) -> [u8; 4] {
    let at = (y * cover::STRIDE + x * 4) as usize;
    [square[at], square[at + 1], square[at + 2], square[at + 3]]
}

#[test]
fn the_cover_is_written_whole_then_named_by_its_counter() {
    let wants = Wants {
        cover: true,
        ..Wants::default()
    };
    let rig = Rig::granted(slow(), None, wants);
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);
    let reader = rig.cover.as_ref().unwrap();
    let mut got = Vec::new();

    let key = "target-test-wide-red";
    let tmp = tempfile::tempdir().unwrap();
    let store = store_with(&tmp, key, 64, 32, [255, 0, 0, 255]);
    let playing = CoverAsk::new(Some(key.into()), Some(store.clone()));

    rig.source.feed(&full_feed("{}", playing.clone()));
    assert_eq!(fake.told().as_deref(), Some(r#"{"cover":2}"#));
    assert_eq!(fake.told().as_deref(), Some(r#"{"pool":[]}"#));
    assert_eq!(reader.read(&mut got), CoverRead::Whole(2));

    assert_eq!(pixel(&got, 128, 10), [0, 0, 0, 0]);
    assert_eq!(pixel(&got, 128, 250), [0, 0, 0, 0]);
    let [r, g, b, a] = pixel(&got, 128, 128);
    assert!(
        r > 200 && g < 60 && b < 60 && a == 255,
        "{:?}",
        (r, g, b, a)
    );

    rig.source.cover(&playing);
    settle();
    assert_eq!(fake.told().as_deref(), Some(r#"{"signals":[],"time":0.0}"#));
    assert!(fake.stdin.try_recv().is_err());

    rig.source.cover(&CoverAsk::new(None, Some(store.clone())));
    assert_eq!(fake.told().as_deref(), Some(r#"{"cover":null}"#));
    assert_eq!(reader.read(&mut got), CoverRead::Whole(4));
    assert!(got.iter().all(|&b| b == 0));

    rig.source.hold();
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));
    rig.source.cover(&playing);
    settle();
    assert!(fake.stdin.try_recv().is_err(), "nothing while paused");
    assert_eq!(reader.seq(), 4, "and nothing written");

    rig.source.take();
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
    rig.source.feed(&full_feed("{}", playing));
    assert_eq!(fake.told().as_deref(), Some(r#"{"cover":6}"#));
    assert_eq!(reader.read(&mut got), CoverRead::Whole(6));

    rig.finish();
}

#[test]
fn a_tall_cover_is_letterboxed_left_and_right() {
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        50,
        100,
        image::Rgba([0, 0, 255, 255]),
    ))
    .write_to(&mut png, image::ImageFormat::Png)
    .unwrap();

    let square = cover_square(png.get_ref()).unwrap();
    assert_eq!(square.len(), cover::PIXEL_BYTES);
    assert_eq!(pixel(&square, 10, 128), [0, 0, 0, 0]);
    assert_eq!(pixel(&square, 128, 128), [0, 0, 255, 255]);
    assert_eq!(pixel(&square, 245, 128), [0, 0, 0, 0]);
    assert_eq!(cover_square(b"not a picture"), None);

    assert_eq!(
        renderers::COVER_SIDE,
        cover::SIZE,
        "hello's size is the mapping's"
    );
}

#[test]
fn the_palette_line_names_its_colours() {
    let keys = |line: &str| {
        let read: serde_json::Value = serde_json::from_str(line).unwrap();
        let named = read["palette"].as_object().unwrap().clone();
        (named.keys().cloned().collect::<Vec<_>>(), named)
    };

    let dark = palette_line(&Palette::default(), None, None);
    assert_eq!(dark.matches('\n').count(), 1, "one line");
    let (names, named) = keys(&dark);
    assert_eq!(
        names,
        [
            "background",
            "surface",
            "text",
            "muted",
            "accent",
            "highlight",
            "dark"
        ]
    );
    assert_eq!(named["background"], "#121212");
    assert_eq!(named["accent"], "#ffb300");
    assert_eq!(named["dark"], true);

    let (_, light) = keys(&palette_line(&Palette::light(), None, None));
    assert_eq!(light["dark"], false);

    let stage = Some(gpui::rgb(0x202020));
    let (names, named) = keys(&palette_line(&Palette::default(), None, stage));
    assert_eq!(names.last().map(String::as_str), Some("stage"));
    assert_eq!(named["stage"], "#202020");

    let seed = Seed {
        primary: Some(gpui::rgb(0xff0000)),
        secondary: Some(gpui::rgb(0x0000ff)),
        lightness: 0.5,
        parts: rox_design::cover::Parts::default(),
    };
    let (names, named) = keys(&palette_line(&Palette::default(), Some(&seed), None));
    assert!(names.contains(&"art_primary".to_string()));
    assert_eq!(named["art_primary"], "#ff0000");
    assert_eq!(named["art_secondary"], "#0000ff");

    let grey = Seed {
        primary: None,
        secondary: None,
        lightness: 0.5,
        parts: rox_design::cover::Parts::default(),
    };
    let (names, _) = keys(&palette_line(&Palette::default(), Some(&grey), None));
    assert_eq!(names.len(), 7, "a cover with no colour adds none");
}

#[test]
fn a_dump_names_the_renderers_its_targets_use() {
    let dump = serde_json::json!({
        "items": [
            { "id": "a", "content": { "kind": "target", "owner": "plugin:bars" } },
            { "id": "g", "content": { "kind": "group", "items": [
                { "id": "b", "content": { "kind": "target", "owner": "plugin:waves" } },
            ] } },
            { "id": "p", "panel_name": "plugin-panel", "owner": "plugin:tones" },
            { "id": "c", "content": { "kind": "target", "owner": "" } },
            {
                "panel_name": "renderer",
                "children": [],
                "info": { "panel": { "owner": "plugin:ember", "width": 1280 } },
            },
            {
                "panel_name": "source browser",
                "info": { "panel": { "owner": "plugin:radio" } },
            },
        ],
    });

    assert_eq!(
        rox_core::settings::roxo::requires(&dump),
        [
            "plugin/radio",
            "plugin/tones",
            "renderer/bars",
            "renderer/ember",
            "renderer/waves"
        ],
        "a Renderer panel names its renderer; a plugin panel's owner is a plugin"
    );
}

#[test]
fn only_a_plugin_owner_names_a_renderer() {
    assert_eq!(renderer_id("plugin:bars"), Some("bars"));
    assert_eq!(renderer_id("plugin:"), None);
    assert_eq!(renderer_id("bars"), None);
    assert_eq!(renderer_id(""), None);
}

#[test]
fn an_empty_target_says_why_and_offers_the_fix() {
    let none = prompt_for(None, None, false).expect("nothing installed says so");
    assert_eq!(none.words, rox_i18n::t!("canvas-target-panel-none"));
    assert_eq!(none.ask, Some(Ask::Fix(Fix::Settings)));

    let unpicked = prompt_for(None, None, true).expect("nothing picked says so");
    assert_eq!(unpicked.words, rox_i18n::t!("canvas-target-panel-empty"));
    assert_eq!(unpicked.ask, Some(Ask::Pick));

    for refused in [Refused::Off, Refused::NotApproved, Refused::Tier] {
        let stopped = Status::Stopped(Some(refused));
        let prompt = prompt_for(None, Some(&stopped), true).expect("a stopped one says so");
        assert_eq!(prompt.words, status_words(None, &stopped));
        assert_eq!(prompt.ask, Some(Ask::Fix(Fix::SwitchOn)));
    }

    let missing = Status::Stopped(Some(Refused::Missing));
    let prompt = prompt_for(None, Some(&missing), true).expect("a missing one says so");
    assert_eq!(prompt.ask, Some(Ask::Fix(Fix::Settings)));

    let quit = Status::Stopped(Some(Refused::Stopped));
    let prompt = prompt_for(None, Some(&quit), true).expect("one that quit says so");
    assert_eq!(prompt.ask, Some(Ask::Fix(Fix::StartAgain)));

    let retrying = Status::Starting(Some("no python3".into()));
    let prompt = prompt_for(None, Some(&retrying), true).expect("a retry says why");
    assert_eq!(prompt.ask, None);

    for status in [
        Status::Starting(None),
        Status::Running,
        Status::Paused,
        Status::Resting,
    ] {
        assert!(
            prompt_for(None, Some(&status), true).is_none(),
            "{status:?}"
        );
    }
}

#[test]
fn a_renderer_never_switched_on_says_so_in_every_place() {
    let refused = Status::Stopped(Some(Refused::NotApproved));
    assert_eq!(
        worded(&refused, true),
        rox_i18n::t!("canvas-target-refused-never")
    );
    assert_eq!(
        worded(&refused, false),
        rox_i18n::t!("canvas-target-refused-not-approved")
    );

    let off = Status::Stopped(Some(Refused::Off));
    assert_eq!(worded(&off, true), worded(&off, false));
    assert_eq!(status_words(None, &refused), worded(&refused, false));
}

#[test]
fn the_hello_carries_the_limit_and_a_change_is_told_once() {
    let rig = Rig::limited(Some(30));
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);
    assert_eq!(*rig.host.hellos.lock().unwrap(), vec![Some(30)]);

    rig.source.max_fps(Some(30));
    settle();
    assert!(
        fake.stdin.try_recv().is_err(),
        "the same limit isn't told again"
    );

    rig.source.max_fps(Some(20));
    assert_eq!(fake.told().as_deref(), Some(r#"{"max_fps":20}"#));

    rig.source.max_fps(None);
    assert_eq!(fake.told().as_deref(), Some(r#"{"max_fps":null}"#));
    assert_eq!(
        rig.host.starts.lock().unwrap().len(),
        1,
        "never started again"
    );
    rig.finish();
}

#[test]
fn a_limit_changed_during_a_pause_goes_on_the_resume_newest_first() {
    let rig = Rig::new(slow());
    let fake = rig.session();
    until("running", || rig.source.status() == Status::Running);
    assert_eq!(*rig.host.hellos.lock().unwrap(), vec![None]);

    rig.source.hold();
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":true}"#));
    rig.source.max_fps(Some(24));
    rig.source.max_fps(Some(12));
    settle();
    assert!(
        fake.stdin.try_recv().is_err(),
        "a paused session hears nothing"
    );

    rig.source.take();
    assert_eq!(fake.told().as_deref(), Some(r#"{"pause":false}"#));
    assert_eq!(fake.told().as_deref(), Some(r#"{"max_fps":12}"#));
    settle();
    assert!(fake.stdin.try_recv().is_err(), "only the newest limit goes");
    rig.finish();
}

#[test]
fn frames_past_the_limit_are_taken_no_more_often_than_it() {
    let rig = Rig::limited(Some(10));
    let mut fake = rig.session();
    until("running", || rig.source.status() == Status::Running);

    fake.writer.frame_at(0, SIZE.0, SIZE.1, pattern(1));
    fake.announce("f 0 0\n");
    until("the first frame", || rig.copies() == 1);
    rig.source.take();

    fake.writer.frame_at(1, SIZE.0, SIZE.1, pattern(2));
    fake.announce("f 1 1\n");
    std::thread::sleep(Duration::from_millis(40));
    assert_eq!(rig.copies(), 1, "the next frame waits out the limit");

    // The copy is counted before its frame is out, so this waits on the frame.
    until("the held frame", || rig.peek().map(|f| f.seq) == Some(2));
    assert_eq!(rig.copies(), 2);
    rig.finish();
}
