// Don't trim mel's config enums to the arms in use: they're how the module states which convention each recipe picked.
pub mod mel;
pub mod models;
pub mod panns;
pub mod resample;
pub mod tempo;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use rox_core::pace::Pace;
use rox_core::settings::AcousticSave;
use rox_library::embeddings::{self, Pending};
use rox_library::links::share;
use rox_library::{embed_tag, store, writer};
use rox_viz::analysis::{self, Analyzer};

use crate::models::Model;

pub use rox_core::acoustic::MODEL;

const BANDS: usize = 28;

pub const DIM: usize = BANDS * 2 + 8;

const RATE: u32 = 44_100;
const WINDOW_SECS: f64 = 10.0;

const PROBES: [f64; 3] = [0.25, 0.5, 0.75];

const FFT: usize = 2048;
const HOP: usize = FFT / 2;
const LO_HZ: f32 = 40.0;
const HI_HZ: f32 = 16_000.0;

const ROLLOFF: f32 = 0.85;

const ONSET_RATIO: f32 = 1.6;
const ONSET_REARM: f32 = 1.15;
const ONSET_FLOOR: f32 = 1e-5;
const ONSET_ATTACK: f32 = 0.4;
const ONSET_RELEASE: f32 = 0.1;

const BATCH: usize = 32;

pub const PACE_FLOOR: usize = 16;

#[derive(Clone)]
pub enum Source {
    Catalog(&'static Model),
    Local(Arc<Local>),
}

pub struct Local {
    pub path: PathBuf,
    pub id: String,
}

pub fn local_id(sha256: &str) -> String {
    format!("local-{}", &sha256[..sha256.len().min(16)])
}

impl Source {
    pub fn id(&self) -> &str {
        match self {
            Source::Catalog(model) => model.id,
            Source::Local(local) => &local.id,
        }
    }

    pub fn label(&self) -> String {
        match self {
            Source::Catalog(model) => model.label.to_string(),
            Source::Local(local) => local
                .path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Custom model".into()),
        }
    }

    pub fn is_builtin(&self) -> bool {
        matches!(self, Source::Catalog(model) if model.id == MODEL)
    }

    pub fn installed(&self) -> bool {
        match self {
            Source::Catalog(model) => model.installed(),
            Source::Local(local) => local.path.is_file(),
        }
    }
}

pub enum Extractor {
    Dsp,
    Panns(Box<panns::Cnn10>),
}

impl Extractor {
    pub fn load(source: &Source) -> Result<Self, String> {
        let net = match source {
            Source::Catalog(model) => match model.id {
                MODEL => return Ok(Extractor::Dsp),
                models::PANNS_CNN10 => panns::Cnn10::load(model)?,
                other => return Err(format!("no extractor is built for {other}")),
            },
            Source::Local(local) => panns::Cnn10::load_from(&local.path)?,
        };
        log::info!(
            "acoustic: {} loaded, running on {}",
            source.id(),
            net.device()
        );
        Ok(Extractor::Panns(Box::new(net)))
    }

    fn dim(&self) -> usize {
        match self {
            Extractor::Dsp => DIM,
            Extractor::Panns(_) => panns::DIM,
        }
    }

    fn describe(&self, path: &Path, duration_ms: u32) -> Result<Vec<f32>, String> {
        let vector = match self {
            Extractor::Dsp => extract(path, duration_ms),
            Extractor::Panns(net) => net.extract(path, duration_ms),
        }?;
        if !usable(&vector) {
            return Err("the description came out with a NaN or an infinity in it".into());
        }
        Ok(vector)
    }
}

#[derive(Default)]
pub struct Progress {
    model: Mutex<String>,
    done: AtomicUsize,
    total: AtomicUsize,
    failed: AtomicUsize,
    current: Mutex<String>,
    cancel: AtomicBool,
    pace: Pace,
}

impl Progress {
    pub fn new(model: &str) -> Self {
        let progress = Progress::default();
        *progress.model.lock().unwrap() = model.to_string();
        progress
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn model(&self) -> String {
        self.model.lock().unwrap().clone()
    }

    pub fn done(&self) -> usize {
        self.done.load(Ordering::Relaxed)
    }

    pub fn total(&self) -> usize {
        self.total.load(Ordering::Relaxed)
    }

    pub fn failed(&self) -> usize {
        self.failed.load(Ordering::Relaxed)
    }

    pub fn current(&self) -> String {
        self.current.lock().unwrap().clone()
    }

    pub fn stopping(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    pub fn secs_per_track(&self) -> Option<f64> {
        self.pace.secs_per_track(self.done())
    }

    pub fn eta_secs(&self) -> Option<f64> {
        self.pace.eta_secs(self.done(), self.total())
    }

    fn keep_going(&self) -> bool {
        !self.cancel.load(Ordering::Relaxed)
    }
}

/// The vectors are kept in the database only: never rewrite someone's files from a button called Estimate.
pub fn measure_pace(source: &Source, db_path: &Path) -> Result<f32, String> {
    let extractor = Extractor::load(source)?;
    let mut conn = store::open(db_path).map_err(|e| e.to_string())?;
    let pending = embeddings::missing(&conn, source.id()).map_err(|e| e.to_string())?;
    let picked = rox_core::pace::sample_indices(pending.len(), rox_core::pace::PROBE_TRACKS);
    if picked.is_empty() {
        return Err("there's nothing left to analyze".into());
    }

    let started = Instant::now();
    let mut vectors = Vec::with_capacity(picked.len());
    let mut last_err = String::new();
    for index in picked {
        let item = &pending[index];
        match extractor.describe(Path::new(&item.path), item.duration_ms) {
            Ok(vector) => vectors.push((item.id, vector)),
            Err(e) => {
                log::warn!("acoustic: probing {}: {e}", item.path);
                last_err = e;
            }
        }
    }

    if vectors.is_empty() {
        return Err(if last_err.is_empty() {
            "nothing decodable".into()
        } else {
            last_err
        });
    }
    let per = started.elapsed().as_secs_f64() / vectors.len() as f64;
    embeddings::upsert_many(&mut conn, source.id(), &vectors).map_err(|e| e.to_string())?;
    Ok(per as f32)
}

/// rox watches its own folders, so the app claims these writes before the watcher reports them.
#[derive(Debug, Default)]
pub struct Analyzed {
    pub described: usize,
    pub tagged: Vec<PathBuf>,
}

pub fn run(
    source: &Source,
    db_path: &Path,
    workers: usize,
    save: AcousticSave,
    progress: &Progress,
) -> Result<Analyzed, String> {
    let extractor = Extractor::load(source)?;
    let mut conn = store::open(db_path).map_err(|e| e.to_string())?;
    let pending = embeddings::missing(&conn, source.id()).map_err(|e| e.to_string())?;
    progress.total.store(pending.len(), Ordering::Relaxed);
    progress.pace.begin();

    // Linked copies of one recording go last, when the first of them has an analysis to share.
    let ids: Vec<i64> = pending.iter().map(|item| item.id).collect();
    let waiting = share::can_wait(&conn, &ids).map_err(|e| e.to_string())?;
    let (copies, firsts): (Vec<Pending>, Vec<Pending>) = pending
        .into_iter()
        .partition(|item| waiting.contains(&item.id));

    let analyze_all = |items: &[Pending], conn: &mut _, out: &mut Analyzed| {
        for batch in items.chunks(BATCH) {
            if !progress.keep_going() {
                break;
            }
            let (vectors, tagged) =
                analyze_batch(&extractor, source.id(), batch, workers, save, progress);
            out.described += vectors.len();
            out.tagged.extend(tagged);
            embeddings::upsert_many(conn, source.id(), &vectors).map_err(|e| e.to_string())?;
        }
        Ok::<(), String>(())
    };

    let mut out = Analyzed::default();
    analyze_all(&firsts, &mut conn, &mut out)?;

    if !copies.is_empty() && progress.keep_going() {
        share::share(&mut conn).map_err(|e| e.to_string())?;
        let left = embeddings::missing(&conn, source.id()).map_err(|e| e.to_string())?;
        let left: Vec<Pending> = left
            .into_iter()
            .filter(|item| waiting.contains(&item.id))
            .collect();

        let shared = copies.len().saturating_sub(left.len());
        out.described += shared;
        progress.done.fetch_add(shared, Ordering::Relaxed);
        analyze_all(&left, &mut conn, &mut out)?;
    }
    Ok(out)
}

/// Never a cue subsong: its image is shared, and the last track to finish would stamp the whole disc.
fn tags_this_track(save: AcousticSave, item: &Pending) -> bool {
    save == AcousticSave::Tags
        && writer::writes_to_file(item.sub)
        && embed_tag::writable(Path::new(&item.path))
}

fn recover(extractor: &Extractor, model: &str, item: &Pending) -> Option<Vec<f32>> {
    if !writer::writes_to_file(item.sub) || !embed_tag::writable(Path::new(&item.path)) {
        return None;
    }
    embed_tag::read(Path::new(&item.path), model, extractor.dim())
}

fn analyze_batch(
    extractor: &Extractor,
    model: &str,
    batch: &[Pending],
    workers: usize,
    save: AcousticSave,
    progress: &Progress,
) -> (Vec<(i64, Vec<f32>)>, Vec<PathBuf>) {
    let cursor = AtomicUsize::new(0);
    let out = Mutex::new(Vec::with_capacity(batch.len()));
    let tagged = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(workers.max(1))
        .min(batch.len().max(1));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    if !progress.keep_going() {
                        break;
                    }
                    let Some(item) = batch.get(cursor.fetch_add(1, Ordering::Relaxed)) else {
                        break;
                    };
                    *progress.current.lock().unwrap() = item.path.clone();

                    if let Some(vector) = recover(extractor, model, item) {
                        out.lock().unwrap().push((item.id, vector));
                        progress.done.fetch_add(1, Ordering::Relaxed);
                        continue;
                    }
                    match extractor.describe(Path::new(&item.path), item.duration_ms) {
                        Ok(vector) => {
                            if tags_this_track(save, item) {
                                let path = PathBuf::from(&item.path);
                                match writer::commit_embedding(&path, model, &vector) {
                                    Ok(()) => tagged.lock().unwrap().push(path),
                                    Err(e) => log::warn!("acoustic: tagging {}: {e}", item.path),
                                }
                            }
                            out.lock().unwrap().push((item.id, vector));
                        }
                        Err(e) => {
                            log::warn!("acoustic: {}: {e}", item.path);
                            progress.failed.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    progress.done.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
    });
    (out.into_inner().unwrap(), tagged.into_inner().unwrap())
}

pub fn extract(path: &Path, duration_ms: u32) -> Result<Vec<f32>, String> {
    let duration = duration_ms as f64 / 1000.0;
    let frames = (WINDOW_SECS * RATE as f64) as usize;
    let locator = rox_library::locator::Locator::Local(path.to_path_buf());

    let single = duration <= WINDOW_SECS;
    let span = (duration - WINDOW_SECS).max(0.0);

    let mut sum = vec![0f64; DIM];
    let mut taken = 0usize;
    let mut last_err = String::new();
    for probe in PROBES {
        let stereo = match rox_playback::engine::decode_window(&locator, span * probe, RATE, frames)
        {
            Ok(stereo) => stereo,
            Err(e) => {
                last_err = e;
                continue;
            }
        };
        let mono: Vec<f32> = stereo
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| (c[0] + c[1]) * 0.5)
            .collect();
        match features(&mono) {
            Some(vector) => {
                for (acc, v) in sum.iter_mut().zip(&vector) {
                    *acc += *v as f64;
                }
                taken += 1;
            }
            None => last_err = "window too short to analyze".into(),
        }
        if single {
            break;
        }
    }
    if taken == 0 {
        return Err(if last_err.is_empty() {
            "nothing decodable".into()
        } else {
            last_err
        });
    }
    Ok(sum.iter().map(|v| (v / taken as f64) as f32).collect())
}

fn features(mono: &[f32]) -> Option<Vec<f32>> {
    if mono.len() < FFT + HOP * 3 {
        return None;
    }
    let mut analyzer = Analyzer::new(FFT);
    let half = FFT / 2;
    let bands = analysis::log_bands(BANDS, LO_HZ, HI_HZ, RATE, half);
    let bin_hz = RATE as f32 / FFT as f32;

    let mut per_band: Vec<Vec<f32>> = (0..BANDS).map(|_| Vec::new()).collect();
    let mut centroid = Vec::new();
    let mut rolloff = Vec::new();
    let mut flux = Flux::default();
    let mut energy = Vec::new();

    let mut start = 0;
    while start + FFT <= mono.len() {
        let frame = &mono[start..start + FFT];
        start += HOP;
        energy.push((frame.iter().map(|s| s * s).sum::<f32>() / FFT as f32).sqrt());
        let mags = analyzer.magnitudes(frame);

        for (values, &(lo, hi)) in per_band.iter_mut().zip(&bands) {
            let sum: f32 = mags[lo..hi].iter().sum();

            values.push(libm::logf(sum / (hi - lo) as f32 + 1e-9));
        }

        let total: f32 = mags.iter().sum();
        if total > 1e-9 {
            let weighted: f32 = mags
                .iter()
                .enumerate()
                .map(|(k, m)| k as f32 * bin_hz * m)
                .sum();
            centroid.push(libm::logf(weighted / total + 1.0));
            let mut running = 0.0;
            let mut edge = half - 1;
            for (k, m) in mags.iter().enumerate() {
                running += m;
                if running >= total * ROLLOFF {
                    edge = k;
                    break;
                }
            }
            rolloff.push(libm::logf(edge as f32 * bin_hz + 1.0));
        }

        flux.push(mags);
    }
    let flux = flux.curve;
    if flux.len() < 2 {
        return None;
    }

    let secs = mono.len() as f32 / RATE as f32;
    let mut out = Vec::with_capacity(DIM);

    let band_stats: Vec<(f32, f32)> = per_band.iter().map(|v| mean_std(v)).collect();
    out.extend(band_stats.iter().map(|(mean, _)| *mean));
    out.extend(band_stats.iter().map(|(_, std)| *std));
    for values in [&centroid, &rolloff, &flux] {
        let (mean, std) = mean_std(values);
        out.push(mean);
        out.push(std);
    }
    out.push(onset_rate(&flux, secs));

    out.push(mean_std(&energy).1);
    debug_assert_eq!(out.len(), DIM);
    Some(out)
}

#[derive(Default)]
struct Flux {
    curve: Vec<f32>,
    previous: Option<Vec<f32>>,
}

impl Flux {
    fn push(&mut self, mags: &[f32]) {
        if let Some(previous) = &self.previous {
            let rise: f32 = mags
                .iter()
                .zip(previous)
                .map(|(m, p)| (m - p).max(0.0))
                .sum();
            self.curve.push(rise / mags.len() as f32);
        }
        match &mut self.previous {
            Some(previous) => {
                previous.clear();
                previous.extend_from_slice(mags);
            }
            None => self.previous = Some(mags.to_vec()),
        }
    }
}

const DRUMS_HZ: f32 = 350.0;

fn novelty_split(mono: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let bins = (DRUMS_HZ / (RATE as f32 / FFT as f32)) as usize;
    let mut analyzer = Analyzer::new(FFT);
    let mut full = Flux::default();
    let mut low = Flux::default();
    let mut start = 0;
    while start + FFT <= mono.len() {
        let mags = analyzer.magnitudes(&mono[start..start + FFT]);
        full.push(mags);
        low.push(&mags[..bins.min(mags.len())]);
        start += HOP;
    }
    (full.curve, low.curve)
}

/// A single NaN poisons the whole library's similarity: standardization spreads it and every score ties.
/// Checked here, where there's still a filename to log.
fn usable(vector: &[f32]) -> bool {
    vector.iter().all(|v| v.is_finite())
}

fn mean_std(values: &[f32]) -> (f32, f32) {
    if values.is_empty() {
        return (0.0, 0.0);
    }
    let n = values.len() as f32;
    let mean = values.iter().sum::<f32>() / n;
    let var = values.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n;
    (mean, var.sqrt())
}

fn onset_rate(flux: &[f32], secs: f32) -> f32 {
    if flux.is_empty() || secs <= 0.0 {
        return 0.0;
    }
    let mut reference = flux[0];
    let mut armed = true;
    let mut count = 0usize;
    for &f in flux {
        if armed && f > ONSET_FLOOR && f > reference * ONSET_RATIO {
            count += 1;
            armed = false;
        } else if !armed && f < reference * ONSET_REARM {
            armed = true;
        }
        let ease = if f > reference {
            ONSET_ATTACK
        } else {
            ONSET_RELEASE
        };
        reference += (f - reference) * ease;
    }
    count as f32 / secs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pending(path: &str, sub: u16) -> Pending {
        Pending {
            id: 1,
            path: path.into(),
            duration_ms: 200_000,
            sub,
        }
    }

    #[test]
    fn only_whole_files_in_a_writable_format_are_offered_a_tag() {
        use AcousticSave::{Database, Tags};

        assert!(tags_this_track(Tags, &pending("/m/a.mp3", 0)));
        assert!(tags_this_track(Tags, &pending("/m/a.flac", 0)));
        assert!(!tags_this_track(Database, &pending("/m/a.mp3", 0)));
        assert!(!tags_this_track(Tags, &pending("/m/a.ogg", 0)));
        assert!(!tags_this_track(Tags, &pending("/m/a.wav", 0)));

        assert!(!tags_this_track(Tags, &pending("/m/disc.flac", 4)));
    }

    fn tone(hz: f32, secs: f32) -> Vec<f32> {
        let n = (secs * RATE as f32) as usize;
        (0..n)
            .map(|i| (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin() * 0.5)
            .collect()
    }

    fn noise(secs: f32) -> Vec<f32> {
        let n = (secs * RATE as f32) as usize;
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        (0..n)
            .map(|_| {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((state >> 40) as f32 / 8388608.0 - 1.0) * 0.5
            })
            .collect()
    }

    fn distance(a: &[f32], b: &[f32]) -> f32 {
        a.iter()
            .zip(b)
            .map(|(x, y)| (x - y) * (x - y))
            .sum::<f32>()
            .sqrt()
    }

    #[test]
    fn a_local_model_is_named_after_its_own_bytes() {
        let one = local_id("0f1ccbde4f8c3cdf29d2fa4006cd3bcd5583c9afe4ebeb76eea334e75f0a08e3");
        let two = local_id("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(one, "local-0f1ccbde4f8c3cdf");
        assert_ne!(one, two);
        assert_eq!(local_id(&one), local_id(&one), "and it's a function");
        assert_ne!(one, MODEL);
        assert_ne!(one, models::PANNS_CNN10);
    }

    #[test]
    fn the_same_window_always_describes_the_same() {
        let audio = tone(440.0, 2.0);
        let first = features(&audio).expect("two seconds is enough to describe");
        let second = features(&audio).unwrap();
        assert_eq!(first.len(), DIM);
        assert_eq!(first, second);
    }

    #[test]
    fn a_description_carrying_a_nan_is_not_usable() {
        assert!(usable(&features(&tone(440.0, 2.0)).unwrap()));
        let mut audio = tone(440.0, 2.0);
        audio[RATE as usize] = f32::NAN;
        let poisoned = features(&audio).expect("it still frames and describes");
        assert!(
            !usable(&poisoned),
            "a NaN sample went through the statistics unnoticed"
        );
        assert!(!usable(&[1.0, f32::INFINITY]));
    }

    #[test]
    fn too_short_a_window_is_refused() {
        assert!(features(&tone(440.0, 0.01)).is_none());
    }

    #[test]
    fn a_tone_and_noise_are_measurably_apart() {
        let a = features(&tone(440.0, 2.0)).unwrap();
        let b = features(&tone(466.0, 2.0)).unwrap();
        let n = features(&noise(2.0)).unwrap();
        let near = distance(&a, &b);
        let far = distance(&a, &n);
        assert!(
            far > near * 5.0,
            "a semitone apart is {near:.2}, noise is {far:.2}"
        );
    }

    fn pulses(per_sec: f32, secs: f32) -> Vec<f32> {
        let n = (secs * RATE as f32) as usize;
        let period = (RATE as f32 / per_sec) as usize;
        const BURST: usize = 220;
        (0..n)
            .map(|i| {
                let phase = i % period;
                if phase < BURST {
                    (1.0 - phase as f32 / BURST as f32) * libm::sinf(i as f32 * 0.7) * 0.8
                } else {
                    0.0
                }
            })
            .collect()
    }

    const BEFORE_THE_FLUX_MOVED: [f32; DIM] = [
        -15.965477,
        -15.965542,
        -15.965542,
        -15.966264,
        -15.9669695,
        -15.966478,
        -15.963373,
        -15.959001,
        -15.956571,
        -15.956884,
        -15.948456,
        -15.942306,
        -15.931433,
        -15.921043,
        -15.903531,
        -15.881925,
        -15.851968,
        -15.806578,
        -15.749245,
        -15.657156,
        -15.514209,
        -15.214363,
        -14.532366,
        -15.310902,
        -15.710731,
        -15.948191,
        -16.123562,
        -16.263449,
        6.1063194,
        6.1047564,
        6.1047564,
        6.102757,
        6.1013722,
        6.1017203,
        6.1052575,
        6.1093645,
        6.1091866,
        6.106963,
        6.1148534,
        6.1175547,
        6.1279283,
        6.1366906,
        6.1538215,
        6.1755953,
        6.2045255,
        6.2501903,
        6.3124237,
        6.408907,
        6.566268,
        6.8987045,
        7.7230873,
        6.7881427,
        6.3496385,
        6.0964665,
        5.912886,
        5.7709303,
        8.687916,
        0.12176965,
        8.972943,
        0.27300486,
        0.00045497756,
        0.0009282503,
        6.0,
        0.050930053,
    ];

    #[test]
    fn pulling_the_flux_curve_out_didnt_move_a_number() {
        assert_eq!(features(&pulses(8.0, 2.0)).unwrap(), BEFORE_THE_FLUX_MOVED);
    }

    #[test]
    fn the_curve_the_tempo_estimator_reads_is_the_one_the_vector_came_from() {
        let audio = pulses(8.0, 2.0);
        let vector = features(&audio).unwrap();
        let curve = novelty_split(&audio).0;
        let (mean, std) = mean_std(&curve);
        assert_eq!((mean, std), (vector[DIM - 4], vector[DIM - 3]));
        let secs = audio.len() as f32 / RATE as f32;
        assert_eq!(onset_rate(&curve, secs), vector[DIM - 2]);
    }

    #[test]
    fn onsets_separate_a_drone_from_a_beat() {
        let rate = DIM - 2;
        let beat = features(&pulses(8.0, 2.0)).unwrap()[rate];
        let held = features(&tone(440.0, 2.0)).unwrap()[rate];
        let hiss = features(&noise(2.0)).unwrap()[rate];
        assert!(
            beat > 4.0,
            "eight pulses a second should register, got {beat}"
        );
        assert_eq!(
            held, 0.0,
            "a held tone starts nothing after its first frame"
        );
        assert_eq!(hiss, 0.0, "steady noise is loud, not busy");
    }
}
