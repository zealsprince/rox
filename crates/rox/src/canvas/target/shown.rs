use super::*;

pub(crate) struct Place<'a> {
    pub(crate) face: Projected,
    pub(crate) room: [f32; 2],
    pub(crate) fit: ImageFit,
    pub(crate) pressed: bool,
    pub(crate) ceiling: [u32; 2],
    pub(crate) settings: &'a serde_json::Value,
    pub(crate) fill: bool,
    /// The frame rate limit holding it, None with no limit.
    pub(crate) max_fps: Option<u32>,
}

pub(super) const HOLD_MAX: Duration = Duration::from_secs(1);

const TICK: Duration = Duration::from_millis(8);

/// Sampled every paint, so a new size's first frame lands under the old rect until announced.
pub(super) struct Holding {
    pub(super) size: [u32; 2],
    pub(super) since: Instant,
    pub(super) told: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Step {
    Tell,
    Wait,
    Hold,
}

pub(super) fn hold_step(
    holding: &mut Option<Holding>,
    (sent, want): (Option<[u32; 2]>, [u32; 2]),
    picture: Option<&Picture>,
    texture_resizes: bool,
    kept: impl FnOnce() -> Kept,
    now: Instant,
) -> Step {
    if holding.is_none()
        && sent.is_some_and(|sent| sent != want)
        && texture_resizes
        && let Some(Picture::External { width, height, .. }) = picture
    {
        *holding = Some(Holding {
            size: [*width, *height],
            since: now,
            told: false,
        });
    }

    let Some(held) = holding.as_mut() else {
        return Step::Tell;
    };

    if held.told {
        let arrived = match picture {
            Some(Picture::External { width, height, .. }) => Some([*width, *height]) == sent,
            Some(Picture::Frame(_)) | None => true,
        };
        if arrived || now.duration_since(held.since) >= HOLD_MAX {
            *holding = None;
        }
        return Step::Hold;
    }

    match kept() {
        Kept::Landed => {
            held.told = true;
            Step::Tell
        }
        Kept::Failed => {
            *holding = None;
            Step::Tell
        }

        Kept::Waiting | Kept::Copying => Step::Wait,
    }
}

pub(crate) struct Shown {
    key: Key,
    host: HostKind,
    target: Option<Target>,
    view: Option<Entity<TextureView>>,
    told: Option<[u32; 2]>,
    settling: Option<([u32; 2], Instant)>,
    _settle: Option<Task<()>>,
    ceiling: Option<[u32; 2]>,
    sent: Option<[u32; 2]>,
    holding: Option<Holding>,
    _tick: Option<Task<()>>,
    fitted: Fitted,
    over: bool,
}

impl Shown {
    pub(crate) fn new(key: Key, host: HostKind) -> Shown {
        Shown {
            key,
            host,
            target: None,
            view: None,
            told: None,
            settling: None,
            _settle: None,
            ceiling: None,
            sent: None,
            holding: None,
            _tick: None,
            fitted: Fitted {
                rect: WHOLE_BOX,
                crop: WHOLE,
            },
            over: false,
        }
    }

    pub(crate) fn key(&self) -> &Key {
        &self.key
    }

    pub(crate) fn target(&self) -> Option<&Target> {
        self.target.as_ref()
    }

    fn want<V: 'static>(&mut self, place: &Place, cx: &mut Context<V>) -> [u32; 2] {
        let percent = match self.key.size {
            Sizing::Fixed(size) => return within_limits(size),
            Sizing::Follow(percent) => percent,
        };

        let ceiling = self.ceiling.unwrap_or(place.ceiling);
        let want = follow_size(place.room, percent, ceiling);
        let Some(told) = self.told else {
            self.told = Some(want);
            return want;
        };
        if want == told {
            self.settling = None;
            return told;
        }

        let now = Instant::now();
        let since = match self.settling {
            Some((size, since)) if size == want => since,
            _ => {
                self.settling = Some((want, now));
                now
            }
        };

        let held = now.duration_since(since);
        if held >= SETTLE && !place.pressed {
            self.settling = None;
            self.told = Some(want);
            return want;
        }

        let wait = SETTLE.saturating_sub(held) + Duration::from_millis(20);
        self._settle = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        }));
        told
    }

    pub(crate) fn paint<V: 'static>(
        &mut self,
        place: Place,
        rest: bool,
        feed: Option<&Feed>,
        cx: &mut Context<V>,
    ) -> (Option<AnyElement>, bool) {
        let want = self.want(&place, cx);

        if self.target.is_none()
            && let Some(id) = renderer_id(&self.key.owner)
        {
            // Displays can be unnamed on the first paint, which strands a session on the fallback.
            if matches!(self.key.size, Sizing::Follow(_)) && cx.displays().is_empty() {
                self.tick(cx);
                return (None, false);
            }

            let ceiling = match self.key.size {
                Sizing::Fixed(size) => size,
                Sizing::Follow(_) => place.ceiling,
            };
            self.ceiling = Some(ceiling);
            self.target = Some(Target::new(
                id,
                ceiling,
                want,
                place.settings,
                place.max_fps,
                self.host,
                cx,
            ));
        }
        if self.target.is_none()
            && let Some(id) = share_id(&self.key.owner)
        {
            self.target = Some(Target::share(id, place.max_fps, cx));
        }
        if let Some(target) = &self.target {
            target.configure(place.settings);
            target.max_fps(place.max_fps);
        }

        if let Some(target) = &self.target {
            if rest && let Some(feed) = feed {
                target.feed(feed);
            }
            target.rest(rest);
        }
        let picture = self.target.as_ref().and_then(Target::take);
        if !rest && let (Some(target), Some(feed)) = (&self.target, feed) {
            target.feed(feed);
        }
        self.size_to(want, picture.as_ref(), cx);

        let busy = self
            .target
            .as_ref()
            .is_some_and(|target| target.texture_asked() || target.texture_released());
        let Some(target) = self.target.as_ref().filter(|_| picture.is_some() || busy) else {
            return (None, false);
        };

        let held = self.holding.as_ref().map(|holding| holding.size);
        let shape = held.or(picture.as_ref().map(Picture::size)).unwrap_or(want);
        self.fitted = fit_box(place.fit, shape, place.room);
        let crop = self.fitted.crop;

        let view = match &self.view {
            Some(view) => view.clone(),
            None => {
                let lender = target.lender();
                let view = cx.new(|cx| TextureView::lending(lender, cx));
                self.view = Some(view.clone());
                view
            }
        };
        let showing = picture.is_some();
        if showing && !rest {
            rox_core::settings::visuals::note_drawn();
        }
        let face = match place.fill {
            true => place.face,
            false => self.fitted.on(place.face),
        };
        #[cfg(debug_assertions)]
        trace_paint(
            &self.key.owner,
            [self.told, self.sent, held],
            want,
            place.room,
            picture.as_ref(),
            crop,
            &face,
        );
        let fill = place.fill.then_some(Fill { fit: place.fit });
        view.update(cx, |view, _| {
            view.show(picture);
            view.place(Some(face));
            view.crop((crop != WHOLE).then_some(crop));
            view.fill(fill);
            view.keep(held);
        });

        (Some(view.into_any_element()), showing)
    }

    fn size_to<V: 'static>(
        &mut self,
        want: [u32; 2],
        picture: Option<&Picture>,
        cx: &mut Context<V>,
    ) {
        let Some(target) = &self.target else {
            return;
        };

        let view = self.view.clone();
        let kept = || view.map_or(Kept::Failed, |view| view.read(cx).kept());
        let step = hold_step(
            &mut self.holding,
            (self.sent, want),
            picture,
            target.texture_resizes(),
            kept,
            Instant::now(),
        );

        match step {
            Step::Tell => {
                target.resize(want);
                self.sent = Some(want);
            }
            Step::Wait => self.tick(cx),
            Step::Hold => {}
        }
    }

    fn tick<V: 'static>(&mut self, cx: &mut Context<V>) {
        self._tick = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TICK).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        }));
    }

    pub(crate) fn aim(&mut self, pointer: Pointer) -> Option<Pointer> {
        let on = |at: [f32; 2]| self.fitted.surface(at);

        let mapped = match pointer {
            Pointer::Move(at) => on(at).map(Pointer::Move),
            Pointer::Down(at, button) => on(at).map(|at| Pointer::Down(at, button)),
            Pointer::Up(at, button) => on(at).map(|at| Pointer::Up(at, button)),
            Pointer::Scroll(at, lines) => on(at).map(|at| Pointer::Scroll(at, lines)),
            Pointer::Leave => None,
        };

        match mapped {
            Some(pointer) => {
                self.over = true;
                Some(pointer)
            }
            None if self.over => {
                self.over = false;
                Some(Pointer::Leave)
            }
            None => None,
        }
    }

    pub(crate) fn hold(&self) {
        if let Some(target) = &self.target {
            target.hold();
        }
    }

    pub(crate) fn release(&self, window: &mut Window, cx: &mut App) {
        if let Some(view) = &self.view {
            view.update(cx, |view, cx| view.release(window, cx));
        }
    }

    pub(crate) fn carry(&self, window: &mut Window, cx: &mut App) {
        if let Some(view) = &self.view {
            view.update(cx, |view, cx| view.leave(window, cx));
        }
    }
}

#[derive(Default)]
pub(crate) struct Reading {
    feed: Option<Feed>,
    tail: bool,
    cover: CoverAsk,
    tempo: Option<Tempo>,
    tags: Option<Tags>,
    playing: bool,
}

impl Reading {
    pub(crate) fn read(
        &mut self,
        hub: &SignalHub,
        running: bool,
        time: impl FnOnce() -> f64,
        palette: String,
    ) {
        self.playing = running;
        let send = if running {
            self.tail = true;
            true
        } else if self.tail {
            self.tail = hub.settling();
            true
        } else {
            false
        };

        let pool = hub.pool();
        self.feed = Some(Feed {
            pool: pool_line(&pool),
            signals: send.then(|| signals_line(&pool, hub, time(), running)),
            playing: running,
            palette: Some(palette),
            cover: Some(self.cover.clone()),
            tempo: self.tempo.clone(),
            tags: self.tags.clone(),
        });
    }

    pub(crate) fn feed(&self) -> Option<&Feed> {
        self.feed.as_ref()
    }

    pub(crate) fn playing(&self) -> bool {
        self.playing
    }

    pub(crate) fn follow_cover(&mut self, ask: &CoverAsk) -> bool {
        if self.cover.same(ask) {
            return false;
        }

        self.cover = ask.clone();
        true
    }

    pub(crate) fn follow_tempo(&mut self, tempo: &Tempo) -> bool {
        if self.tempo.as_ref() == Some(tempo) {
            return false;
        }

        self.tempo = Some(tempo.clone());
        true
    }

    pub(crate) fn follow_tags(&mut self, tags: &Tags) -> bool {
        if self.tags.as_ref() == Some(tags) {
            return false;
        }

        self.tags = Some(tags.clone());
        true
    }
}

#[derive(Default)]
pub(crate) struct Targets {
    shown: HashMap<String, Shown>,
    reading: Reading,
    installed: Option<(u64, bool)>,
    left: Option<(gpui::WindowId, Vec<String>)>,
    device: f32,
}

pub(crate) fn holds_targets(canvas: &CanvasState) -> bool {
    let mut found = false;
    canvas.walk(&mut |item, _| found |= matches!(item.content, Content::Target { .. }));
    found
}

pub(crate) fn holds_resting(canvas: &CanvasState) -> bool {
    let mut found = false;
    canvas
        .walk(&mut |item, _| found |= matches!(item.content, Content::Target { rests: true, .. }));
    found
}

impl Targets {
    pub(crate) fn window(&mut self, window: &Window) {
        self.device = rox_core::settings::visuals::density(window.scale_factor());
    }

    fn device(&self) -> f32 {
        if self.device > 0. { self.device } else { 1. }
    }

    pub(crate) fn read(
        &mut self,
        hub: &SignalHub,
        running: bool,
        time: impl FnOnce() -> f64,
        palette: String,
    ) {
        self.reading.read(hub, running, time, palette);
    }

    pub(crate) fn follow_cover(&mut self, ask: CoverAsk) {
        if !self.reading.follow_cover(&ask) {
            return;
        }

        for target in self
            .shown
            .values()
            .filter_map(|shown| shown.target.as_ref())
        {
            target.cover(&ask);
        }
    }

    pub(crate) fn follow_tempo(&mut self, tempo: Tempo) {
        if !self.reading.follow_tempo(&tempo) {
            return;
        }

        for target in self
            .shown
            .values()
            .filter_map(|shown| shown.target.as_ref())
        {
            target.tempo(&tempo);
        }
    }

    pub(crate) fn follow_tags(&mut self, tags: Tags) {
        if !self.reading.follow_tags(&tags) {
            return;
        }

        for target in self
            .shown
            .values()
            .filter_map(|shown| shown.target.as_ref())
        {
            target.tags(&tags);
        }
    }

    pub(crate) fn point(&mut self, id: &str, pointer: Pointer) {
        let Some(shown) = self.shown.get_mut(id) else {
            return;
        };

        if let Some(pointer) = shown.aim(pointer)
            && let Some(target) = &shown.target
        {
            target.point(pointer);
        }
    }

    fn any_installed(&mut self) -> bool {
        let generation = rox_services::plugins::generation();
        match self.installed {
            Some((seen, installed)) if seen == generation => installed,
            _ => {
                let installed = !renderers::all().is_empty();
                self.installed = Some((generation, installed));
                installed
            }
        }
    }

    pub(crate) fn element<V: 'static>(
        &mut self,
        item: &CanvasItem,
        face: Option<Projected>,
        rest: [f32; 2],
        design: bool,
        press: impl Fn(&mut V, &str, Ask, &mut Window, &mut Context<V>) + 'static,
        cx: &mut Context<V>,
    ) -> Vec<AnyElement> {
        let device = self.device();
        let Some(key) = key_of(&item.content, device) else {
            return Vec::new();
        };
        let Content::Target {
            rests,
            fit,
            config,
            prompt,
            max_fps,
            ..
        } = &item.content
        else {
            return Vec::new();
        };
        let picked = renderer_id(&key.owner).is_some() || share_id(&key.owner).is_some();
        let installed = !design && *prompt && !picked && self.any_installed();
        let ceiling = match key.size {
            Sizing::Follow(percent) => ceiling(cx, device, percent),
            Sizing::Fixed(size) => size,
        };

        let shown = self
            .shown
            .entry(item.id.clone())
            .or_insert_with(|| Shown::new(key.clone(), HostKind::Target));
        if shown.key != key {
            *shown = Shown::new(key.clone(), HostKind::Target);
        }

        let Some(face) = face else {
            shown.hold();
            return Vec::new();
        };

        let place = Place {
            face,
            room: rest.map(|side| side * device),
            fit: *fit,
            pressed: false,
            ceiling,
            settings: config,
            fill: false,
            max_fps: rox_panel_api::pace::fps(*max_fps),
        };
        let resting = *rests && !self.reading.playing();
        let (view, showing) = shown.paint(place, resting, self.reading.feed(), cx);
        let mut elements: Vec<AnyElement> = view.into_iter().collect();
        if showing {
            return elements;
        }

        if design {
            let name = shown
                .target
                .as_ref()
                .and_then(Target::name)
                .or_else(|| renderer_id(&key.owner).map(str::to_string))
                .unwrap_or_default();
            elements.push(empty_box(&face.corners, name));
            return elements;
        }

        if !*prompt {
            return elements;
        }

        let status = picked.then(|| shown.target.as_ref().map_or(Status::Paused, Target::status));
        if let Some(prompt) = prompt_for(renderer_id(&key.owner), status.as_ref(), installed) {
            let id = item.id.clone();
            let press = prompt.ask.map(|ask| {
                cx.listener(move |this: &mut V, _: &gpui::MouseDownEvent, window, cx| {
                    press(this, &id, ask, window, cx)
                })
            });
            elements.push(prompt_box(&face.corners, prompt, press));
        }
        elements
    }

    pub(crate) fn status(&self, item: &CanvasItem) -> Option<Status> {
        let key = key_of(&item.content, self.device())?;
        if renderer_id(&key.owner).is_none() && share_id(&key.owner).is_none() {
            return None;
        }

        let target = self
            .shown
            .get(&item.id)
            .filter(|shown| shown.key == key)
            .and_then(|shown| shown.target.as_ref());
        Some(target.map_or(Status::Paused, Target::status))
    }

    pub(crate) fn drawn(&self, id: &str) -> Option<[u32; 2]> {
        self.shown.get(id)?.told
    }

    pub(crate) fn start_again(&self, id: &str) {
        if let Some(target) = self.shown.get(id).and_then(|shown| shown.target.as_ref()) {
            target.start_again();
        }
    }

    pub(crate) fn hold(&self, id: &str) {
        if let Some(shown) = self.shown.get(id) {
            shown.hold();
        }
    }

    pub(crate) fn keep(&mut self, canvas: &CanvasState, window: &mut Window, cx: &mut App) {
        let device = self.device();
        self.shown.retain(|id, shown| {
            let kept = canvas
                .find(id)
                .and_then(|item| key_of(&item.content, device))
                .is_some_and(|key| key == shown.key);

            if !kept {
                shown.release(window, cx);
            }
            kept
        });
    }

    pub(crate) fn carry(&mut self, window: &mut Window, cx: &mut App) {
        for shown in self.shown.values() {
            shown.carry(window, cx);
        }
    }

    pub(crate) fn clear(&mut self, window: &mut Window, cx: &mut App) {
        let ran = self
            .shown
            .values()
            .filter(|shown| shown.target.is_some())
            .filter_map(|shown| renderer_id(&shown.key.owner).map(str::to_string))
            .collect();
        self.left = Some((window.window_handle().window_id(), ran));

        for shown in self.shown.values() {
            shown.release(window, cx);
        }
        self.shown.clear();
    }

    pub(crate) fn arrive(&mut self, window: &Window) {
        let Some((from, ran)) = self.left.take() else {
            return;
        };
        if from == window.window_handle().window_id() {
            return;
        }

        for id in ran {
            log::info!("render target {id}: moved window, starting again");
        }
    }
}

#[cfg(debug_assertions)]
pub(crate) fn tracing() -> bool {
    static ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var_os("ROX_TRACE_TARGETS").is_some());
    *ON
}

#[cfg(debug_assertions)]
fn trace_paint(
    owner: &str,
    [told, sent, held]: [Option<[u32; 2]>; 3],
    want: [u32; 2],
    room: [f32; 2],
    picture: Option<&Picture>,
    crop: gpui::Bounds<f32>,
    face: &Projected,
) {
    if !tracing() {
        return;
    }
    let crop = match (held, picture) {
        (None, Some(picture)) => picture.source(crop),
        _ => crop,
    };

    let pixel = |frame: &Frame, x: u32, y: u32| {
        let at = (y.min(frame.height - 1) * frame.width + x.min(frame.width - 1)) as usize * 4;
        frame
            .rgba8
            .get(at..at + 3)
            .map_or([0; 3], |p| [p[0], p[1], p[2]])
    };
    let (kind, size, extent, seq, sample) = match picture {
        Some(Picture::Frame(frame)) if frame.width > 0 && frame.height > 0 => {
            let [w, h] = [frame.width, frame.height];
            let sample = [
                pixel(frame, 2, 2),
                pixel(frame, w / 2, h / 4),
                pixel(frame, w - 3, h - 3),
            ];
            ("copy", [w, h], [w, h], frame.seq, format!("{sample:?}"))
        }
        Some(Picture::Frame(_)) => ("copy", [0, 0], [0, 0], 0, String::new()),
        Some(Picture::External {
            width,
            height,
            extent,
        }) => ("texture", [*width, *height], *extent, 0, String::new()),
        None => ("none", [0, 0], [0, 0], 0, String::new()),
    };
    let (kind, extent) = match held {
        Some(size) => ("kept", size),
        None => (kind, extent),
    };
    let rect = [
        crop.origin.x * extent[0] as f32,
        crop.origin.y * extent[1] as f32,
        crop.size.width * extent[0] as f32,
        crop.size.height * extent[1] as f32,
    ];
    let (origin, span) = bbox(&face.corners);

    log::info!(
        "trace {owner}: at {} room {:.0}x{:.0} told {told:?} sent {sent:?} want {want:?} {kind} {}x{} seq {seq} \
         rect {:.0},{:.0} {:.0}x{:.0} of {}x{} box {:.0},{:.0} {:.0}x{:.0} px {sample}",
        rox_frames::clock_ns(),
        room[0],
        room[1],
        size[0],
        size[1],
        rect[0],
        rect[1],
        rect[2],
        rect[3],
        extent[0],
        extent[1],
        origin[0],
        origin[1],
        span[0],
        span[1],
    );
}

fn empty_box(corners: &[[f32; 2]; 4], name: String) -> AnyElement {
    let (origin, extent) = bbox(corners);

    div()
        .absolute()
        .left(px(origin[0]))
        .top(px(origin[1]))
        .w(px(extent[0]))
        .h(px(extent[1]))
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_dashed()
        .border_color(palette::text_faint())
        .text_xs()
        .text_color(palette::text_faint())
        .child(SharedString::from(name))
        .into_any_element()
}
