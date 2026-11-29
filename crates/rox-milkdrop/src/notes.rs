//! What projectM says went wrong with a preset it ran anyway.
//!
//! A shader that doesn't compile and a texture that isn't found are only
//! log lines in libprojectM: the preset loads, on a stand-in. This module
//! reads those lines back into a small typed set and works out which preset
//! each belongs to.
//!
//! projectM calls its log callback on the thread that called into it, before
//! that call returns. Every engine has a thread of its own, so each worker
//! keeps a [`Ledger`] and reads only what its own calls produced. Nothing
//! here is shared between engines.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// What a loaded preset is running without.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum NoteKind {
    /// The warp shader didn't compile. projectM drops it and warps the mesh
    /// without one.
    WarpShader,
    /// The composite shader didn't compile. projectM's plain one stands in.
    CompositeShader,
    /// No file by this name in the texture folders, or none that decodes.
    /// A placeholder is sampled instead.
    Texture(String),
}

/// For rox's own log, beside the preset's path.
impl std::fmt::Display for NoteKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NoteKind::WarpShader => f.write_str("its warp shader didn't compile"),

            NoteKind::CompositeShader => f.write_str("its composite shader didn't compile"),

            NoteKind::Texture(name) => write!(f, "its texture \"{name}\" wasn't found"),
        }
    }
}

/// One line of projectM's log, as far as a preset's notes go.
#[derive(Debug, PartialEq, Eq)]
enum Line {
    /// The GLSL compiler's or linker's own message. It comes just before
    /// the line that says which shader it was.
    Compiler(String),
    Note(NoteKind, String),
}

/// The wording is libprojectM's at the pinned commit: `PerPixelMesh.cpp`,
/// `FinalComposite.cpp`, `TextureManager.cpp` and `Shader.cpp`. Matched on
/// the tag and a phrase, so a reworded tail still reads.
fn parse(message: &str) -> Option<Line> {
    let message = message.trim();

    if let Some(rest) = message.strip_prefix("[Shader] Error ") {
        let detail = rest.split_once(": ").map_or("", |(_, detail)| detail);
        return Some(Line::Compiler(detail.trim().to_string()));
    }

    if let Some(rest) = message.strip_prefix("[PerPixelMesh] Error ") {
        if !rest.contains("warp shader") {
            return None;
        }
        // "loading warp shader code:<reason>" or "compiling warp shader code."
        let detail = rest.split_once(':').map_or("", |(_, detail)| detail);
        return Some(Line::Note(NoteKind::WarpShader, detail.trim().to_string()));
    }

    if let Some(rest) = message.strip_prefix("[FinalComposite] Error ") {
        if !rest.contains("fallback shader") {
            return None;
        }
        // "loading composite warp shader code: <reason> - Using fallback
        // shader." or "compiling composite warp shader code - Using ...".
        let detail = rest
            .split_once(": ")
            .map_or("", |(_, detail)| detail)
            .rsplit_once(" - Using fallback shader")
            .map_or("", |(detail, _)| detail);
        return Some(Line::Note(
            NoteKind::CompositeShader,
            detail.trim().to_string(),
        ));
    }

    if let Some(rest) = message.strip_prefix("[TextureManager] Failed to find requested texture \"")
    {
        let name = rest.strip_suffix('"').unwrap_or(rest);
        // An empty name is a random pick that had nothing to pick from, and
        // names no file anybody could add.
        if name.is_empty() {
            return None;
        }
        return Some(Line::Note(
            NoteKind::Texture(name.to_string()),
            String::new(),
        ));
    }

    None
}

/// The preset on screen and what has been reported about it.
struct Shown {
    path: PathBuf,
    /// A soft cut draws the outgoing preset beside this one until here, and
    /// a line from a frame in between could be either one's.
    settled: Instant,
    reported: HashSet<NoteKind>,
}

/// One worker's reading of projectM's log, between its own calls.
///
/// A load compiles the preset's shaders and looks its textures up before the
/// load call returns, so what's logged inside the call is that preset's. A
/// shape's image is looked up on every frame it draws, so those lines come
/// from the render call, and during a soft cut two presets render. Lines
/// from a frame inside a blend are dropped: a missing image is asked for
/// again on the first frame after it.
#[derive(Default)]
pub(crate) struct Ledger {
    loading: Option<PathBuf>,
    shown: Option<Shown>,
    compiler: Option<String>,
    pending: Vec<(NoteKind, String)>,
    /// Raw lines since the last load began, so a line projectM repeats on
    /// every frame reaches rox's log once.
    logged: HashSet<String>,
}

impl Ledger {
    /// A load call is about to start. Whatever is unread came from frames of
    /// an earlier preset, and is dropped instead of landing on this one.
    pub(crate) fn begin(&mut self, path: PathBuf) {
        self.pending.clear();
        self.compiler = None;
        self.logged.clear();
        self.loading = Some(path);
    }

    /// Takes a line from the log callback. False for a line already taken
    /// since the last load began, which doesn't need logging again.
    pub(crate) fn take_line(&mut self, message: &str) -> bool {
        let fresh = self.logged.insert(message.to_string());

        match parse(message) {
            Some(Line::Compiler(detail)) => self.compiler = Some(detail),
            Some(Line::Note(kind, detail)) => {
                // The compiler's message is the detail of the shader line
                // that follows it.
                let detail = match kind {
                    NoteKind::Texture(_) => detail,
                    _ if detail.is_empty() => self.compiler.take().unwrap_or_default(),
                    _ => {
                        self.compiler = None;
                        detail
                    }
                };

                let reported = self.loading.is_none()
                    && self
                        .shown
                        .as_ref()
                        .is_none_or(|shown| shown.reported.contains(&kind));
                let held = self.pending.iter().any(|(pending, _)| *pending == kind);
                if !reported && !held {
                    self.pending.push((kind, detail));
                }
            }
            None => {}
        }

        fresh
    }

    /// The load call returned. On a load that went up, what was logged inside
    /// the call is that preset's, and frames count for it once `blend` has
    /// passed. A refused load leaves the preset that was up where it was.
    pub(crate) fn loaded(
        &mut self,
        up: bool,
        blend: Duration,
        now: Instant,
    ) -> Vec<(NoteKind, String)> {
        let notes = std::mem::take(&mut self.pending);
        self.compiler = None;
        let Some(path) = self.loading.take() else {
            return Vec::new();
        };
        if !up {
            return Vec::new();
        }

        self.shown = Some(Shown {
            path,
            settled: now + blend,
            reported: notes.iter().map(|(kind, _)| kind.clone()).collect(),
        });
        notes
    }

    /// A frame rendered. What it logged belongs to the preset on screen
    /// when that preset is the only one drawing.
    pub(crate) fn rendered(&mut self, now: Instant) -> Option<(PathBuf, Vec<(NoteKind, String)>)> {
        if self.pending.is_empty() {
            return None;
        }

        let notes = std::mem::take(&mut self.pending);
        let shown = self.shown.as_mut().filter(|shown| now >= shown.settled)?;
        shown
            .reported
            .extend(notes.iter().map(|(kind, _)| kind.clone()));
        Some((shown.path.clone(), notes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(kind: NoteKind) -> Option<Line> {
        Some(Line::Note(kind, String::new()))
    }

    #[test]
    fn a_missing_texture_is_named() {
        assert_eq!(
            parse("[TextureManager] Failed to find requested texture \"clouds\""),
            note(NoteKind::Texture("clouds".into()))
        );
        assert_eq!(
            parse("[TextureManager] Failed to find requested texture \"my \"best\" tile\"\n"),
            note(NoteKind::Texture("my \"best\" tile".into()))
        );
    }

    /// A random pick with no texture to pick from asks for the empty name.
    #[test]
    fn a_texture_with_no_name_is_no_note() {
        assert_eq!(
            parse("[TextureManager] Failed to find requested texture \"\""),
            None
        );
    }

    #[test]
    fn the_texture_lines_about_the_host_callback_are_no_note() {
        assert_eq!(
            parse(
                "[TextureManager] Callback provided texture ID for \"clouds\" but width/height \
                 are invalid; falling back to filesystem"
            ),
            None
        );
        assert_eq!(
            parse(
                "[TextureManager] Failed to create OpenGL texture from callback pixel data for \
                 \"clouds\"; falling back to filesystem"
            ),
            None
        );
    }

    #[test]
    fn a_composite_shader_that_fell_back_reads_with_or_without_a_reason() {
        assert_eq!(
            parse(
                "[FinalComposite] Error compiling composite warp shader code - Using fallback \
                 shader."
            ),
            note(NoteKind::CompositeShader)
        );
        assert_eq!(
            parse(
                "[FinalComposite] Error loading composite warp shader code: [MilkdropShader] \
                 Preset composite shader is missing \"shader_body\" entry point. - Using \
                 fallback shader."
            ),
            Some(Line::Note(
                NoteKind::CompositeShader,
                "[MilkdropShader] Preset composite shader is missing \"shader_body\" entry point."
                    .into()
            ))
        );
    }

    #[test]
    fn a_warp_shader_that_was_dropped_reads_with_or_without_a_reason() {
        assert_eq!(
            parse("[PerPixelMesh] Error compiling warp shader code."),
            note(NoteKind::WarpShader)
        );
        assert_eq!(
            parse(
                "[PerPixelMesh] Error loading warp shader code:[MilkdropShader] Preset warp \
                 shader has no closing brace."
            ),
            Some(Line::Note(
                NoteKind::WarpShader,
                "[MilkdropShader] Preset warp shader has no closing brace.".into()
            ))
        );
    }

    #[test]
    fn the_compilers_message_is_kept_for_the_shader_line_after_it() {
        assert_eq!(
            parse("[Shader] Error compiling fragment shader: 0:12(3): error: syntax error"),
            Some(Line::Compiler("0:12(3): error: syntax error".into()))
        );
        assert_eq!(
            parse("[Shader] Error linking compiled shader program: undefined main"),
            Some(Line::Compiler("undefined main".into()))
        );
    }

    #[test]
    fn everything_else_projectm_logs_is_no_note() {
        for line in [
            "[MilkdropPreset] Could not parse preset file \"/p/a.milk\".",
            "[GladLoader] GLAD    GL API was loaded successfully",
            "[GLResolver] No current GL context present: none",
            "[PresetFactoryManager] Warning: extension \".milk\" already has a factory. New \
             factory handler ignored.",
            "[PerPixelMesh] Error drawing the mesh",
            "[FinalComposite] Error drawing the composite",
            "Using fallback shader",
            "",
        ] {
            assert_eq!(parse(line), None, "{line}");
        }
    }

    const TEXTURE_CLOUDS: &str = "[TextureManager] Failed to find requested texture \"clouds\"";
    const TEXTURE_STAMP: &str = "[TextureManager] Failed to find requested texture \"stamp\"";
    const COMPOSITE: &str =
        "[FinalComposite] Error compiling composite warp shader code - Using fallback shader.";
    const WARP: &str = "[PerPixelMesh] Error compiling warp shader code.";

    fn load(ledger: &mut Ledger, path: &str, lines: &[&str], now: Instant) -> Vec<NoteKind> {
        ledger.begin(PathBuf::from(path));
        for line in lines {
            ledger.take_line(line);
        }
        kinds(ledger.loaded(true, Duration::ZERO, now))
    }

    fn kinds(notes: Vec<(NoteKind, String)>) -> Vec<NoteKind> {
        notes.into_iter().map(|(kind, _)| kind).collect()
    }

    #[test]
    fn what_a_load_logs_belongs_to_that_load() {
        let now = Instant::now();
        let mut ledger = Ledger::default();

        assert_eq!(
            load(&mut ledger, "/p/a.milk", &[TEXTURE_CLOUDS, COMPOSITE], now),
            vec![
                NoteKind::Texture("clouds".into()),
                NoteKind::CompositeShader
            ]
        );
        assert_eq!(load(&mut ledger, "/p/b.milk", &[], now), vec![]);
        assert_eq!(
            load(&mut ledger, "/p/a.milk", &[WARP], now),
            vec![NoteKind::WarpShader]
        );
    }

    /// Both shaders can sample one texture, and each asks for it.
    #[test]
    fn a_texture_two_shaders_ask_for_is_one_note() {
        let now = Instant::now();
        let mut ledger = Ledger::default();

        assert_eq!(
            load(
                &mut ledger,
                "/p/a.milk",
                &[TEXTURE_CLOUDS, TEXTURE_CLOUDS],
                now
            ),
            vec![NoteKind::Texture("clouds".into())]
        );
    }

    #[test]
    fn each_shader_gets_its_own_compiler_message() {
        let mut ledger = Ledger::default();
        ledger.begin(PathBuf::from("/p/a.milk"));
        ledger.take_line("[Shader] Error compiling fragment shader: warp went wrong");
        ledger.take_line(WARP);
        ledger.take_line(COMPOSITE);

        assert_eq!(
            ledger.loaded(true, Duration::ZERO, Instant::now()),
            vec![
                (NoteKind::WarpShader, "warp went wrong".to_string()),
                (NoteKind::CompositeShader, String::new()),
            ]
        );
    }

    /// The shape of a missing shape image: asked for on every frame, the
    /// frames after the next load began included.
    #[test]
    fn a_line_from_a_frame_after_the_next_load_began_stays_off_both_presets() {
        let start = Instant::now();
        let blend = Duration::from_secs(3);
        let mut ledger = Ledger::default();

        assert_eq!(load(&mut ledger, "/p/a.milk", &[], start), vec![]);
        ledger.take_line(TEXTURE_STAMP);
        let (path, notes) = ledger.rendered(start).expect("a's own frame");
        assert_eq!(path, PathBuf::from("/p/a.milk"));
        assert_eq!(kinds(notes), vec![NoteKind::Texture("stamp".into())]);

        // A frame of a's logs, and b's load begins before the worker reads it.
        ledger.take_line(TEXTURE_CLOUDS);
        ledger.begin(PathBuf::from("/p/b.milk"));
        assert_eq!(ledger.loaded(true, blend, start), vec![]);

        // Both presets draw until the blend is over, and a's image is still
        // missing on each of those frames.
        ledger.take_line(TEXTURE_STAMP);
        assert_eq!(ledger.rendered(start + Duration::from_secs(1)), None);
        ledger.take_line(TEXTURE_STAMP);
        assert_eq!(ledger.rendered(start + Duration::from_secs(2)), None);

        // Past the blend only b draws, so a line from here is b's.
        assert_eq!(ledger.rendered(start + Duration::from_secs(4)), None);
        ledger.take_line(TEXTURE_CLOUDS);
        let (path, notes) = ledger
            .rendered(start + Duration::from_secs(4))
            .expect("b's own frame");
        assert_eq!(path, PathBuf::from("/p/b.milk"));
        assert_eq!(kinds(notes), vec![NoteKind::Texture("clouds".into())]);
    }

    #[test]
    fn a_line_repeated_every_frame_is_one_note_and_one_log_line() {
        let now = Instant::now();
        let mut ledger = Ledger::default();
        load(&mut ledger, "/p/a.milk", &[], now);

        assert!(ledger.take_line(TEXTURE_STAMP));
        assert!(ledger.rendered(now).is_some());
        for _ in 0..3 {
            assert!(!ledger.take_line(TEXTURE_STAMP));
            assert_eq!(ledger.rendered(now), None);
        }

        // The same preset loaded again is a new load, and says it again.
        assert_eq!(load(&mut ledger, "/p/a.milk", &[], now), vec![]);
        assert!(ledger.take_line(TEXTURE_STAMP));
        assert!(ledger.rendered(now).is_some());
    }

    #[test]
    fn a_refused_load_keeps_its_lines_off_the_preset_still_up() {
        let now = Instant::now();
        let mut ledger = Ledger::default();
        load(&mut ledger, "/p/a.milk", &[], now);

        ledger.begin(PathBuf::from("/p/broken.milk"));
        ledger.take_line(TEXTURE_CLOUDS);
        assert_eq!(ledger.loaded(false, Duration::ZERO, now), vec![]);
        assert_eq!(ledger.rendered(now), None);

        // a is still the one drawing, and its frames still count for it.
        ledger.take_line(TEXTURE_STAMP);
        let (path, _) = ledger.rendered(now).expect("a's own frame");
        assert_eq!(path, PathBuf::from("/p/a.milk"));
    }

    #[test]
    fn a_line_with_no_preset_up_is_dropped() {
        let mut ledger = Ledger::default();
        ledger.take_line(TEXTURE_CLOUDS);
        assert_eq!(ledger.rendered(Instant::now()), None);
    }
}
