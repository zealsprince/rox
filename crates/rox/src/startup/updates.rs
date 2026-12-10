//! The update check: ask GitHub for the newest published release, weigh its
//! tag against the running build, and cache the result in settings. A launch
//! runs it at most once a day when the toggle allows; the About window's
//! button checks regardless. [`updater`](crate::startup::updater) acts on
//! the answer.
//!
//! ## Release candidates
//!
//! A candidate is a GitHub prerelease tagged with a semver suffix
//! (`v1.25.0-rc.1`), ordered the way semver says: above every `1.24.x`,
//! below `1.25.0`. Candidates stay out of the check unless the user opts in,
//! except that a candidate build always sees them, so `rc.1` learns about
//! `rc.2` and then the stable release.
//!
//! ## Majors
//!
//! The update is the newest release of the running build's own major. Only a
//! build already on that release looks at the next major, and only the build
//! marked by [`BRIDGE_TO`] may install it, behind the About window's confirm
//! step. Every other build shows that the next major exists and installs from
//! the bridge.

use std::ops::RangeInclusive;
use std::sync::RwLock;
use std::time::{SystemTime, UNIX_EPOCH};

use semver::Version;
use serde::Deserialize;

use rox_core::settings::{Settings, UpdateCache};
use rox_net::providers::agent;

use crate::startup::updater;

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// Set by hand, and only in the last release of a major: the next major this
/// build may install. None in every other release, so no build can cross a
/// major unless it was cut as the bridge to it.
pub const BRIDGE_TO: Option<u64> = Some(2);

/// The list rather than the "latest" endpoint, which hides prereleases. A
/// build whose major has scrolled off the page reaches that major's last
/// release through the next major's [`MARKER`], so the newest few are enough.
const RELEASES: &str = "https://api.github.com/repos/zealsprince/rox/releases?per_page=10";

/// One release, by tag: `v` and the version follow.
const RELEASE_BY_TAG: &str = "https://api.github.com/repos/zealsprince/rox/releases/tags/v";

/// The asset every release of a new major carries, `{"from":"1.36.5"}`: the
/// one release of the previous major it converts data from.
const MARKER: &str = "bridge.json";

/// The marker is a few dozen bytes. Anything near this isn't one.
const MARKER_CAP: u64 = 1024;

/// Tag fetches on the way down to the next major. Three reach a build four
/// majors behind and keep the worst check at five of the hour's 60 API calls.
const MAX_HOPS: u64 = 3;

const CHECK_INTERVAL: u64 = 24 * 60 * 60;

/// The version the menubar chip announces, a live static because the
/// menubar reads it per frame. Shown even to installs that can't update
/// themselves.
static AVAILABLE: RwLock<Option<String>> = RwLock::new(None);

pub fn available() -> Option<String> {
    AVAILABLE.read().unwrap().clone()
}

/// Runs when the cache or the dismissal moves, never per frame.
pub fn refresh_available(settings: &Settings) {
    let version = settings
        .session
        .update_cache
        .as_ref()
        .filter(|cache| {
            let release = Release::from_cache(cache);
            // A major this build can't install leaves nothing to click toward.
            release.offered(settings)
                && release.offer() != Offer::Notice
                && settings.session.update_dismissed.as_deref() != Some(cache.latest.as_str())
        })
        .map(|cache| cache.latest.clone());
    *AVAILABLE.write().unwrap() = version;
}

/// Remembered across restarts; a newer release brings the chip back.
pub fn dismiss(version: String) {
    Settings::update(move |s| s.session.update_dismissed = Some(version));
    *AVAILABLE.write().unwrap() = None;
}

#[derive(Clone)]
pub struct Release {
    pub version: String,
    pub url: String,
    /// Empty on a release rebuilt from the settings cache; the updater
    /// refetches.
    pub assets: Vec<Asset>,
    /// A next major's marker, when it names a release of this build's major.
    /// Cached, so a page drawn from the cache can't offer a crossing the next
    /// major would refuse.
    pub bridge_from: Option<String>,
}

#[derive(Clone)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub bytes: u64,
}

/// What a newer release lets this build do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Offer {
    /// The same major: downloads the way every update does.
    Update,
    /// The next major, seen from its bridge build: installs only through the
    /// About window's confirm step.
    Bridge,
    /// A major this build can't install: shown with its release notes.
    Notice,
}

impl Release {
    pub fn from_cache(cache: &UpdateCache) -> Self {
        Release {
            version: cache.latest.clone(),
            url: cache.url.clone(),
            assets: Vec::new(),
            bridge_from: cache.bridge_from.clone(),
        }
    }

    /// A tag that doesn't parse reads as not newer, so a bad cache never
    /// prompts an update.
    pub fn is_new(&self) -> bool {
        is_newer(&self.version, CURRENT).unwrap_or(false)
    }

    /// A new major converts saved data one way, so it's offered and never
    /// installed unasked.
    pub fn is_major(&self) -> bool {
        crosses_major(&self.version, CURRENT).unwrap_or(false)
    }

    pub fn is_prerelease(&self) -> bool {
        is_prerelease(&self.version)
    }

    pub fn offer(&self) -> Offer {
        offer_for(
            &self.version,
            CURRENT,
            BRIDGE_TO,
            self.bridge_from.as_deref(),
        )
    }

    /// The cache can hold a candidate from a check made with the toggle on, so
    /// the chip asks this rather than [`Self::is_new`].
    pub fn offered(&self, settings: &Settings) -> bool {
        self.is_new() && (!self.is_prerelease() || wants_prereleases(settings))
    }
}

/// A candidate build always wants candidates, or it would sit on `rc.1`
/// while `rc.2` fixed its bugs.
pub fn wants_prereleases(settings: &Settings) -> bool {
    settings.prerelease_updates || is_prerelease(CURRENT)
}

#[derive(Deserialize)]
struct Api {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

/// Err when nothing published parses as a version, so callers never cache
/// a junk tag. Blocks: background executor only.
pub fn fetch_latest() -> Result<Release, String> {
    let listed: Vec<Api> = serde_json::from_str(&get_api(RELEASES)?).map_err(|e| e.to_string())?;
    let current = Version::parse(CURRENT).map_err(|e| e.to_string())?;

    resolve(
        listed,
        wants_prereleases(&Settings::load()),
        &current,
        |api| {
            fetch_marker(api).unwrap_or_else(|e| {
                log::warn!("update check: {MARKER}: {e}");
                None
            })
        },
        |from| {
            get_api(&format!("{RELEASE_BY_TAG}{from}"))
                .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()))
        },
    )
    .ok_or_else(|| "no published release carries a version tag".to_string())
}

/// [`decide`], and when that finds nothing newer than this build, a [`walk`]
/// down from the nearest listed major past the next one.
fn resolve(
    mut listed: Vec<Api>,
    include_prereleases: bool,
    current: &Version,
    mut marker: impl FnMut(&Api) -> Option<Version>,
    mut tagged: impl FnMut(&Version) -> Result<Api, String>,
) -> Option<Release> {
    let start = listed
        .iter()
        .enumerate()
        .filter_map(|(index, api)| Some((index, listed_version(api, include_prereleases)?)))
        .filter(|(_, version)| version.major > current.major + 1)
        .min_by(|(_, a), (_, b)| a.major.cmp(&b.major).then(b.cmp(a)));

    // pick never takes a release past the next major, so pulling one out
    // leaves decide's answer as it was.
    let start = start.map(|(index, version)| (version, listed.swap_remove(index)));
    let decided = decide(
        listed,
        include_prereleases,
        current,
        &mut marker,
        &mut tagged,
    );

    let newer = |release: &Release| Version::parse(&release.version).is_ok_and(|v| v > *current);
    if decided.as_ref().is_some_and(newer) {
        return decided;
    }

    start
        .and_then(|(version, api)| {
            walk(
                version,
                api,
                include_prereleases,
                current,
                &mut marker,
                &mut tagged,
            )
        })
        .or(decided)
}

/// Follows markers down from `version` one major a hop until a `from` lands
/// in `current`'s major, then settles it the way [`decide`] settles one hop.
/// None on any break, so half a chain offers nothing.
fn walk(
    mut version: Version,
    mut api: Api,
    include_prereleases: bool,
    current: &Version,
    marker: &mut impl FnMut(&Api) -> Option<Version>,
    tagged: &mut impl FnMut(&Version) -> Result<Api, String>,
) -> Option<Release> {
    // The hop count is fixed by the majors, so a chain past the cap costs no
    // request at all.
    if version.major.saturating_sub(current.major + 1) > MAX_HOPS {
        return None;
    }

    loop {
        let from = marker(&api)?;

        // Exactly one major down, so the walk always ends and never skips a
        // major's conversion.
        if version.major.checked_sub(1) != Some(from.major) {
            log::warn!("update check: v{version} names v{from}, not the major below");
            return None;
        }

        if from.major == current.major {
            return match crossing(Some(from), current) {
                Crossing::Catch(from) => {
                    let own = fetch_tagged(tagged, &from)?;
                    let accepted = accept_tagged(own, &from, include_prereleases, current);
                    if accepted.is_none() {
                        log::warn!("update check: v{from} isn't an update for {current}");
                    }

                    accepted.map(|(own, own_api)| release(&own, own_api, None))
                }

                Crossing::Offer(from) => Some(release(&version, api, from)),
            };
        }

        let hop = fetch_tagged(tagged, &from)?;
        if listed_version(&hop, include_prereleases).as_ref() != Some(&from) {
            log::warn!("update check: v{from} isn't the release its marker names");
            return None;
        }

        version = from;
        api = hop;
    }
}

fn fetch_tagged(
    tagged: &mut impl FnMut(&Version) -> Result<Api, String>,
    from: &Version,
) -> Option<Api> {
    tagged(from)
        .map_err(|e| log::warn!("update check: v{from}: {e}"))
        .ok()
}

/// [`fetch_latest`] past the list, with the marker and the tag fetch passed
/// in so every branch runs without a network.
fn decide(
    listed: Vec<Api>,
    include_prereleases: bool,
    current: &Version,
    marker: impl FnOnce(&Api) -> Option<Version>,
    tagged: impl FnOnce(&Version) -> Result<Api, String>,
) -> Option<Release> {
    let (version, api) = pick(listed, include_prereleases, current)?;

    if version.major != current.major + 1 {
        return Some(release(&version, api, None));
    }

    // A marker that can't be read leaves the next major as it was before
    // markers existed.
    match crossing(marker(&api), current) {
        Crossing::Offer(from) => Some(release(&version, api, from)),

        Crossing::Catch(from) => {
            match tagged(&from).map(|own| accept_tagged(own, &from, include_prereleases, current)) {
                Ok(Some((own, own_api))) => return Some(release(&own, own_api, None)),
                Ok(None) => log::warn!("update check: v{from} isn't an update for {current}"),
                Err(e) => log::warn!("update check: v{from}: {e}"),
            }

            // Still a notice: the next major won't take this build's data.
            Some(release(&version, api, Some(from)))
        }
    }
}

/// Same agent and headers for every API call, so the tag fetch can't drift
/// from the list.
fn get_api(url: &str) -> Result<String, String> {
    agent()
        .get(url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())
}

fn release(version: &Version, api: Api, bridge_from: Option<Version>) -> Release {
    Release {
        version: version.to_string(),
        url: api.html_url,
        assets: api
            .assets
            .into_iter()
            .map(|a| Asset {
                name: a.name,
                url: a.browser_download_url,
                bytes: a.size,
            })
            .collect(),
        bridge_from: bridge_from.map(|from| from.to_string()),
    }
}

/// Ok(None) when the release carries no marker. The download URL comes from
/// the API answer and redirects to GitHub's asset host, which the agent
/// follows. No Accept header: that's for the API, and the checksum fetch
/// sends none either.
fn fetch_marker(api: &Api) -> Result<Option<Version>, String> {
    use std::io::Read;

    let Some(asset) = api.assets.iter().find(|a| a.name == MARKER) else {
        return Ok(None);
    };

    if asset.size > MARKER_CAP {
        return Err(format!(
            "{} bytes, past the {MARKER_CAP} byte cap",
            asset.size
        ));
    }

    let response = agent()
        .get(&asset.browser_download_url)
        .call()
        .map_err(|e| rox_net::providers::net_reason(&e))?;

    // One byte past the cap, so an oversized body is refused, never cut.
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(MARKER_CAP + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MARKER_CAP {
        return Err(format!("past the {MARKER_CAP} byte cap"));
    }

    parse_marker(&bytes).map(Some)
}

#[derive(Deserialize)]
struct Marker {
    from: String,
}

/// The version goes into a URL. semver's grammar has no room for a slash or
/// a query, and build metadata is refused outright.
fn parse_marker(bytes: &[u8]) -> Result<Version, String> {
    let marker: Marker = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let from = Version::parse(marker.from.trim_start_matches('v')).map_err(|e| e.to_string())?;

    if !from.build.is_empty() {
        return Err(format!("{from} carries build metadata"));
    }

    Ok(from)
}

/// What a next major's marker leaves this build to do.
#[derive(Debug, PartialEq)]
enum Crossing {
    /// The marker names a newer release of this build's own major, which
    /// comes first.
    Catch(Version),
    /// Offer the next major. A `from` in this build's major rides along for
    /// [`offer_for`]; a missing marker or one naming another major is None.
    Offer(Option<Version>),
}

fn crossing(from: Option<Version>, current: &Version) -> Crossing {
    match from {
        Some(from) if from.major == current.major && from > *current => Crossing::Catch(from),
        Some(from) if from.major == current.major => Crossing::Offer(Some(from)),
        _ => Crossing::Offer(None),
    }
}

/// The release the marker sent this build to, held to everything [`pick`]
/// holds a listed one to, and to being exactly the release asked for.
fn accept_tagged(
    api: Api,
    from: &Version,
    include_prereleases: bool,
    current: &Version,
) -> Option<(Version, Api)> {
    let (version, api) = pick(vec![api], include_prereleases, current)?;
    (version == *from && version.major == current.major && version > *current)
        .then_some((version, api))
}

/// GitHub's prerelease flag and the tag's suffix both count, so a release
/// flagged by hand hides with the candidates.
///
/// The newest release of `current`'s major wins when it's newer. Only past
/// that does the next major count, never one further out. With neither, the
/// answer is the newest release at or below `current`'s major, which isn't
/// new and so reads as up to date.
fn pick(listed: Vec<Api>, include_prereleases: bool, current: &Version) -> Option<(Version, Api)> {
    let mut eligible: Vec<(Version, Api)> = listed
        .into_iter()
        .filter_map(|api| Some((listed_version(&api, include_prereleases)?, api)))
        .collect();
    eligible.sort_by(|(a, _), (b, _)| b.cmp(a));

    let newest_in = |majors: RangeInclusive<u64>| {
        eligible
            .iter()
            .position(|(version, _)| majors.contains(&version.major))
    };
    let next = current.major + 1;
    let chosen = match newest_in(current.major..=current.major) {
        Some(index) if eligible[index].0 > *current => Some(index),
        _ => newest_in(next..=next).or_else(|| newest_in(0..=current.major)),
    };

    chosen.map(|index| eligible.swap_remove(index))
}

/// None for a draft, a tag that isn't a version, or a candidate the check
/// leaves out.
fn listed_version(api: &Api, include_prereleases: bool) -> Option<Version> {
    if api.draft {
        return None;
    }

    let version = Version::parse(api.tag_name.trim_start_matches('v')).ok()?;
    let prerelease = api.prerelease || !version.pre.is_empty();
    (include_prereleases || !prerelease).then_some(version)
}

/// None-safe like [`is_newer`]: a version that doesn't parse is an
/// [`Offer::Update`], which [`Release::is_new`] then keeps from showing.
///
/// `from` is the next major's marker. Naming another release of this build's
/// major, it means the next major would refuse this build's data, bridge or
/// not.
fn offer_for(latest: &str, current: &str, bridge: Option<u64>, from: Option<&str>) -> Offer {
    let (Ok(latest), Ok(current)) = (Version::parse(latest), Version::parse(current)) else {
        return Offer::Update;
    };
    let refused = from
        .and_then(|from| Version::parse(from).ok())
        .is_some_and(|from| from.major == current.major && from != current);

    if latest.major <= current.major {
        Offer::Update
    } else if latest.major == current.major + 1 && bridge == Some(latest.major) && !refused {
        Offer::Bridge
    } else {
        Offer::Notice
    }
}

/// The launch check's download, which never takes a major: those wait for the
/// About window's confirm step.
fn auto_installs(release: &Release, enabled: bool, can_update: bool) -> bool {
    enabled && release.is_new() && release.offer() == Offer::Update && can_update
}

/// A failed fetch leaves the old cache and its timestamp alone, so the next
/// launch retries. With auto-download on, a newer release rolls straight
/// into the updater where the install can update itself.
pub fn check_on_launch(cx: &mut gpui::App) {
    let settings = Settings::load();
    // Seed the chip even when no check is due.
    refresh_available(&settings);
    // A first launch hasn't been asked yet: the welcome window offers the
    // toggle, and the next launch honours the answer.
    if rox_core::settings::first_run() || !auto_check_due(&settings) {
        return;
    }
    let auto_download = settings.download_updates;
    let check = cx.background_executor().spawn(async move {
        match fetch_latest() {
            Ok(release) => {
                Settings::update(|s| s.session.update_cache = Some(cache(&release)));
                refresh_available(&Settings::load());
                if auto_installs(&release, auto_download, updater::can_update())
                    && let Some(job) = updater::begin(&release)
                {
                    job();
                }
            }
            Err(e) => log::warn!("update check: {e}"),
        }
    });
    // The chip's static is outside gpui's reactivity, so repaint by hand.
    cx.spawn(async move |cx| {
        check.await;
        cx.refresh().ok();
    })
    .detach();
}

pub fn cache(release: &Release) -> UpdateCache {
    UpdateCache {
        checked_at: now(),
        latest: release.version.clone(),
        url: release.url.clone(),
        bridge_from: release.bridge_from.clone(),
    }
}

fn auto_check_due(settings: &Settings) -> bool {
    settings.check_updates
        && settings
            .session
            .update_cache
            .as_ref()
            .is_none_or(|c| now().saturating_sub(c.checked_at) >= CHECK_INTERVAL)
}

/// Zero before the epoch, which just makes the next check due.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// None when either doesn't parse, so "nightly" doesn't sort as zero.
fn is_newer(latest: &str, current: &str) -> Option<bool> {
    Some(Version::parse(latest).ok()? > Version::parse(current).ok()?)
}

/// None when either doesn't parse, like [`is_newer`].
fn crosses_major(latest: &str, current: &str) -> Option<bool> {
    Some(Version::parse(latest).ok()?.major > Version::parse(current).ok()?.major)
}

fn is_prerelease(version: &str) -> bool {
    Version::parse(version).is_ok_and(|v| !v.pre.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_versions() {
        assert_eq!(is_newer("1.2.0", "1.1.9"), Some(true));
        assert_eq!(is_newer("1.1.10", "1.1.9"), Some(true));
        assert_eq!(is_newer("1.1.2", "1.1.2"), Some(false));
        assert_eq!(is_newer("1.0.0", "1.1.0"), Some(false));
        assert_eq!(is_newer("nightly", "1.1.2"), None);
    }

    #[test]
    fn candidates_sort_below_their_release_and_above_the_last_one() {
        assert_eq!(is_newer("1.25.0-rc.1", "1.24.9"), Some(true));
        assert_eq!(is_newer("1.25.0-rc.1", "1.25.0"), Some(false));
        assert_eq!(is_newer("1.25.0", "1.25.0-rc.1"), Some(true));
        assert_eq!(is_newer("1.25.0-rc.2", "1.25.0-rc.1"), Some(true));
        assert_eq!(is_newer("1.25.0-rc.10", "1.25.0-rc.9"), Some(true));
        assert!(is_prerelease("1.25.0-rc.1"));
        assert!(!is_prerelease("1.25.0"));
        assert!(!is_prerelease("nightly"));
    }

    #[test]
    fn a_new_major_is_noticed() {
        assert_eq!(crosses_major("2.0.0", "1.34.3"), Some(true));
        assert_eq!(crosses_major("2.0.0-rc.1", "1.34.3"), Some(true));
        assert_eq!(crosses_major("1.35.0", "1.34.3"), Some(false));
        assert_eq!(crosses_major("2.1.0", "2.0.0-rc.1"), Some(false));
        assert_eq!(crosses_major("1.99.0", "2.0.0"), Some(false));
    }

    #[test]
    fn an_unparsed_version_never_crosses() {
        assert_eq!(crosses_major("nightly", "1.34.3"), None);
        assert_eq!(crosses_major("2.0.0", "dev"), None);
    }

    fn listed(tag: &str, draft: bool, prerelease: bool) -> Api {
        Api {
            tag_name: tag.to_string(),
            html_url: format!("https://github.com/zealsprince/rox/releases/tag/{tag}"),
            draft,
            prerelease,
            assets: Vec::new(),
        }
    }

    #[test]
    fn picks_by_version_and_toggle() {
        let releases = || {
            vec![
                listed("v1.25.0-rc.1", false, true),
                listed("v1.24.0", false, false),
                listed("v1.26.0", true, false),
                listed("v1.23.6", false, false),
                listed("nightly", false, false),
            ]
        };
        let current = Version::new(1, 20, 0);
        let (stable, _) = pick(releases(), false, &current).unwrap();
        assert_eq!(stable.to_string(), "1.24.0");
        let (candidate, api) = pick(releases(), true, &current).unwrap();
        assert_eq!(candidate.to_string(), "1.25.0-rc.1");
        assert!(api.html_url.ends_with("v1.25.0-rc.1"));
        let flagged = vec![
            listed("v1.24.1", false, true),
            listed("v1.24.0", false, false),
        ];
        assert_eq!(
            pick(flagged, false, &current).unwrap().0.to_string(),
            "1.24.0"
        );
        assert!(pick(vec![listed("nightly", false, false)], true, &current).is_none());
    }

    fn picked(listed: Vec<Api>, include_prereleases: bool, current: &str) -> String {
        let current = Version::parse(current).unwrap();
        pick(listed, include_prereleases, &current)
            .unwrap()
            .0
            .to_string()
    }

    #[test]
    fn an_own_major_update_wins_over_a_newer_major() {
        let releases = || {
            vec![
                listed("v2.1.0", false, false),
                listed("v2.0.0", false, false),
                listed("v1.36.5", false, false),
                listed("v1.36.4", false, false),
            ]
        };
        assert_eq!(picked(releases(), false, "1.36.4"), "1.36.5");
        assert_eq!(picked(releases(), false, "1.30.0"), "1.36.5");
    }

    #[test]
    fn the_tip_of_a_major_sees_the_next_one() {
        let releases = vec![
            listed("v3.0.0", false, false),
            listed("v2.1.0", false, false),
            listed("v2.0.0", false, false),
            listed("v1.36.5", false, false),
        ];
        // Never two majors out, even when that one is the newest overall.
        assert_eq!(picked(releases, false, "1.36.5"), "2.1.0");
    }

    #[test]
    fn with_no_next_major_the_tip_is_up_to_date() {
        let releases = || {
            vec![
                listed("v3.0.0", false, false),
                listed("v1.36.5", false, false),
                listed("v1.36.4", false, false),
            ]
        };
        assert_eq!(picked(releases(), false, "1.36.5"), "1.36.5");
        // A build newer than anything listed in its major still answers with
        // something that isn't new.
        assert_eq!(picked(releases(), false, "1.37.0"), "1.36.5");
    }

    #[test]
    fn candidates_follow_the_toggle_in_both_majors() {
        let releases = || {
            vec![
                listed("v2.0.0-rc.1", false, true),
                listed("v1.37.0-rc.1", false, true),
                listed("v1.36.5", false, false),
            ]
        };
        // Off: the tip sees no next major yet, and the older build only its own.
        assert_eq!(picked(releases(), false, "1.36.5"), "1.36.5");
        assert_eq!(picked(releases(), false, "1.36.4"), "1.36.5");
        // On: the own-major candidate still comes first.
        assert_eq!(picked(releases(), true, "1.36.5"), "1.37.0-rc.1");
        assert_eq!(picked(releases(), true, "1.37.0-rc.1"), "2.0.0-rc.1");

        let next_only = vec![
            listed("v2.0.0-rc.2", false, true),
            listed("v2.0.0-rc.1", false, true),
            listed("v1.36.5", false, false),
        ];
        assert_eq!(picked(next_only, true, "1.36.5"), "2.0.0-rc.2");
    }

    #[test]
    fn unparsed_tags_stay_out_of_every_major() {
        let releases = vec![
            listed("nightly", false, false),
            listed("v2.x", false, false),
            listed("v2.0.0", true, false),
            listed("v1.36.5", false, false),
        ];
        assert_eq!(picked(releases, false, "1.36.5"), "1.36.5");
    }

    #[test]
    fn only_the_bridge_offers_the_next_major() {
        assert_eq!(offer_for("1.36.5", "1.36.4", Some(2), None), Offer::Update);
        assert_eq!(offer_for("2.0.0", "1.36.5", Some(2), None), Offer::Bridge);
        assert_eq!(
            offer_for("2.0.0-rc.1", "1.36.5", Some(2), None),
            Offer::Bridge
        );
        assert_eq!(offer_for("2.0.0", "1.36.5", None, None), Offer::Notice);
        assert_eq!(offer_for("3.0.0", "1.36.5", Some(2), None), Offer::Notice);
        assert_eq!(offer_for("3.0.0", "1.36.5", Some(3), None), Offer::Notice);
        assert_eq!(offer_for("3.0.0", "2.9.0", None, None), Offer::Notice);
        assert_eq!(offer_for("nightly", "1.36.5", Some(2), None), Offer::Update);
    }

    #[test]
    fn a_marker_naming_another_release_turns_the_bridge_into_a_notice() {
        assert_eq!(
            offer_for("2.0.0", "1.36.5", Some(2), Some("1.36.5")),
            Offer::Bridge
        );
        assert_eq!(
            offer_for("2.0.0", "1.36.5", None, Some("1.36.5")),
            Offer::Notice
        );
        assert_eq!(
            offer_for("2.0.0", "1.36.6", Some(2), Some("1.36.5")),
            Offer::Notice
        );
        assert_eq!(
            offer_for("2.0.0", "1.36.5", Some(2), Some("1.36.6")),
            Offer::Notice
        );

        // Another major or junk is no marker at all.
        assert_eq!(
            offer_for("2.0.0", "1.36.5", Some(2), Some("2.0.0")),
            Offer::Bridge
        );
        assert_eq!(
            offer_for("2.0.0", "1.36.5", Some(2), Some("junk")),
            Offer::Bridge
        );
        assert_eq!(
            offer_for("1.36.6", "1.36.5", Some(2), Some("1.36.4")),
            Offer::Update
        );
    }

    #[test]
    fn a_marker_reads_only_a_clean_version() {
        assert_eq!(
            parse_marker(br#"{"from":"1.36.5"}"#),
            Ok(Version::new(1, 36, 5))
        );
        assert_eq!(
            parse_marker(br#"{"from":"v1.36.5","notes":"later fields are fine"}"#),
            Ok(Version::new(1, 36, 5))
        );
        assert_eq!(
            parse_marker(br#"{"from":"1.37.0-rc.1"}"#).map(|v| v.to_string()),
            Ok("1.37.0-rc.1".to_string())
        );

        let refused: [&[u8]; 7] = [
            br#"{"from":"1.36.5+build"}"#,
            br#"{"from":"1.36.5/../../x"}"#,
            br#"{"from":"latest"}"#,
            br#"{"from":136}"#,
            br#"{"to":"1.36.5"}"#,
            b"",
            b"\xff\xfe",
        ];
        for bytes in refused {
            assert!(
                parse_marker(bytes).is_err(),
                "{}",
                String::from_utf8_lossy(bytes)
            );
        }
    }

    #[test]
    fn the_marker_sends_a_build_behind_it_to_its_own_major() {
        let v = |text: &str| Version::parse(text).unwrap();
        let current = v("1.36.5");

        assert_eq!(
            crossing(Some(v("1.36.6")), &current),
            Crossing::Catch(v("1.36.6"))
        );
        assert_eq!(
            crossing(Some(v("1.36.5")), &current),
            Crossing::Offer(Some(v("1.36.5")))
        );
        assert_eq!(
            crossing(Some(v("1.36.4")), &current),
            Crossing::Offer(Some(v("1.36.4")))
        );
        assert_eq!(crossing(Some(v("2.0.0")), &current), Crossing::Offer(None));
        assert_eq!(crossing(Some(v("0.9.0")), &current), Crossing::Offer(None));
        assert_eq!(crossing(None, &current), Crossing::Offer(None));
    }

    #[test]
    fn the_tagged_release_is_held_to_the_listed_rules() {
        let v = |text: &str| Version::parse(text).unwrap();
        let current = v("1.36.4");
        let accepted = |api: Api, from: &str, include: bool| {
            accept_tagged(api, &v(from), include, &current).map(|(version, _)| version.to_string())
        };

        assert_eq!(
            accepted(listed("v1.36.5", false, false), "1.36.5", false).as_deref(),
            Some("1.36.5")
        );
        assert_eq!(
            accepted(listed("v1.36.5", true, false), "1.36.5", false),
            None
        );
        assert_eq!(
            accepted(listed("v1.36.6", false, false), "1.36.5", false),
            None
        );
        assert_eq!(
            accepted(listed("nightly", false, false), "1.36.5", false),
            None
        );

        // Matching what was asked for isn't enough on its own.
        assert_eq!(
            accepted(listed("v1.36.4", false, false), "1.36.4", false),
            None
        );
        assert_eq!(
            accepted(listed("v1.36.3", false, false), "1.36.3", false),
            None
        );
        assert_eq!(
            accepted(listed("v2.0.0", false, false), "2.0.0", false),
            None
        );

        assert_eq!(
            accepted(listed("v1.36.5", false, true), "1.36.5", false),
            None
        );
        assert_eq!(
            accepted(listed("v1.36.5", false, true), "1.36.5", true).as_deref(),
            Some("1.36.5")
        );
        assert_eq!(
            accepted(listed("v1.37.0-rc.1", false, false), "1.37.0-rc.1", false),
            None
        );
    }

    /// What a build sees once the next major has filled the page.
    fn next_major_page() -> Vec<Api> {
        (0..10)
            .rev()
            .map(|minor| listed(&format!("v2.{minor}.0"), false, false))
            .collect()
    }

    /// The decided release and what it lets `current` do under `bridge`. The
    /// tag fetch answers `tagged`, and panics when nothing should ask.
    fn decided(
        page: Vec<Api>,
        current: &str,
        bridge: Option<u64>,
        marker: Option<&str>,
        tagged: Option<Result<Api, String>>,
    ) -> (Release, Offer) {
        let marker = marker.map(|m| Version::parse(m).unwrap());
        let expected = marker.clone();
        let release = decide(
            page,
            false,
            &Version::parse(current).unwrap(),
            |_| marker,
            |from| {
                assert_eq!(Some(from), expected.as_ref());
                tagged.expect("no tag fetch on this path")
            },
        )
        .unwrap();
        let offer = offer_for(
            &release.version,
            current,
            bridge,
            release.bridge_from.as_deref(),
        );
        (release, offer)
    }

    #[test]
    fn a_build_that_slept_lands_on_its_majors_last_release() {
        let (release, offer) = decided(
            next_major_page(),
            "1.36.4",
            None,
            Some("1.36.5"),
            Some(Ok(listed("v1.36.5", false, false))),
        );
        assert_eq!(release.version, "1.36.5");
        assert!(release.url.ends_with("/v1.36.5"));
        assert_eq!(release.bridge_from, None);
        assert_eq!(offer, Offer::Update);

        // The recorded release, as the tag endpoint answers it on its own.
        let listing: Vec<serde_json::Value> = serde_json::from_str(LISTING).unwrap();
        let recorded: Api = serde_json::from_value(listing[0].clone()).unwrap();
        let (release, offer) = decided(
            next_major_page(),
            "1.23.6",
            None,
            Some("1.24.0"),
            Some(Ok(recorded)),
        );
        assert_eq!(release.version, "1.24.0");
        assert_eq!(offer, Offer::Update);
        assert!(release.assets.iter().any(|a| a.name == "SHA256SUMS.txt"));
    }

    #[test]
    fn the_release_the_marker_names_crosses_as_before() {
        let (release, offer) = decided(next_major_page(), "1.36.5", Some(2), Some("1.36.5"), None);
        assert_eq!(release.version, "2.9.0");
        assert_eq!(release.bridge_from.as_deref(), Some("1.36.5"));
        assert_eq!(offer, Offer::Bridge);

        let (_, offer) = decided(next_major_page(), "1.36.5", None, Some("1.36.5"), None);
        assert_eq!(offer, Offer::Notice);
    }

    #[test]
    fn a_build_past_the_marked_release_only_sees_a_notice() {
        let (release, offer) = decided(next_major_page(), "1.36.6", Some(2), Some("1.36.5"), None);
        assert_eq!(release.version, "2.9.0");
        assert_eq!(offer, Offer::Notice);
    }

    #[test]
    fn without_a_usable_marker_the_next_major_is_offered_as_before() {
        for marker in [None, Some("2.0.0"), Some("0.9.0")] {
            let (release, offer) = decided(next_major_page(), "1.36.5", Some(2), marker, None);
            assert_eq!(release.version, "2.9.0");
            assert_eq!(release.bridge_from, None);
            assert_eq!(offer, Offer::Bridge, "{marker:?}");

            let (_, offer) = decided(next_major_page(), "1.36.5", None, marker, None);
            assert_eq!(offer, Offer::Notice, "{marker:?}");
        }
    }

    #[test]
    fn a_marked_release_that_cant_be_had_leaves_a_notice() {
        let unreachable = Err("service returned 404".to_string());
        let draft = Ok(listed("v1.36.6", true, false));
        let wrong = Ok(listed("v1.36.7", false, false));
        for tagged in [unreachable, draft, wrong] {
            let (release, offer) = decided(
                next_major_page(),
                "1.36.5",
                Some(2),
                Some("1.36.6"),
                Some(tagged),
            );
            assert_eq!(release.version, "2.9.0");
            assert_eq!(release.bridge_from.as_deref(), Some("1.36.6"));
            assert_eq!(offer, Offer::Notice);
        }
    }

    #[test]
    fn an_own_major_update_on_the_page_never_reads_a_marker() {
        let mut page = next_major_page();
        page.push(listed("v1.36.5", false, false));
        let release = decide(
            page,
            false,
            &Version::new(1, 36, 4),
            |_| panic!("no marker on this path"),
            |_| panic!("no tag fetch on this path"),
        )
        .unwrap();
        assert_eq!(release.version, "1.36.5");
    }

    /// Ten releases of one major, newest first.
    fn page_of(major: u64) -> Vec<Api> {
        (0..10)
            .rev()
            .map(|minor| listed(&format!("v{major}.{minor}.0"), false, false))
            .collect()
    }

    /// Every version answers the tag fetch with its own plain release.
    fn published<'a>(versions: &[&'a str]) -> Vec<(&'a str, Result<Api, String>)> {
        versions
            .iter()
            .map(|version| (*version, Ok(listed(&format!("v{version}"), false, false))))
            .collect()
    }

    /// [`resolve`] over `page`. A release's marker is looked up by its version
    /// in `markers`, and a tag fetch takes its answer out of `tags`, a 404 once
    /// it's gone. Also the versions the tag fetch was asked for.
    fn walked(
        page: Vec<Api>,
        current: &str,
        bridge: Option<u64>,
        markers: &[(&str, &str)],
        mut tags: Vec<(&str, Result<Api, String>)>,
    ) -> (Option<(Release, Offer)>, Vec<String>) {
        let mut asked = Vec::new();
        let resolved = resolve(
            page,
            false,
            &Version::parse(current).unwrap(),
            |api| {
                let version = api.tag_name.trim_start_matches('v');
                markers
                    .iter()
                    .find(|(of, _)| *of == version)
                    .map(|(_, from)| Version::parse(from).unwrap())
            },
            |from| {
                asked.push(from.to_string());
                match tags.iter().position(|(of, _)| *of == from.to_string()) {
                    Some(index) => tags.swap_remove(index).1,
                    None => Err("service returned 404".to_string()),
                }
            },
        );

        let resolved = resolved.map(|release| {
            let from = release.bridge_from.as_deref();
            let offer = offer_for(&release.version, current, bridge, from);
            (release, offer)
        });
        (resolved, asked)
    }

    /// The version [`decide`] lands on for a page with no next major, which
    /// never reads a marker.
    fn today(page: Vec<Api>, current: &str) -> Option<String> {
        decide(
            page,
            false,
            &Version::parse(current).unwrap(),
            |_| panic!("no marker without a next major"),
            |_| panic!("no tag fetch without a next major"),
        )
        .map(|release| release.version)
    }

    #[test]
    fn three_majors_up_the_markers_lead_to_the_own_majors_last_release() {
        let markers = [("4.9.0", "3.2.1"), ("3.2.1", "2.9.4"), ("2.9.4", "1.36.5")];
        let tags = published(&["3.2.1", "2.9.4", "1.36.5"]);
        let (resolved, asked) = walked(page_of(4), "1.36.4", Some(2), &markers, tags);

        let (release, offer) = resolved.unwrap();
        assert_eq!(release.version, "1.36.5");
        assert!(release.url.ends_with("/v1.36.5"));
        assert_eq!(release.bridge_from, None);
        assert_eq!(offer, Offer::Update);
        assert_eq!(asked, ["3.2.1", "2.9.4", "1.36.5"]);
    }

    #[test]
    fn the_bridge_two_majors_behind_crosses_to_the_next_majors_last_release() {
        let markers = [("3.9.0", "2.9.4"), ("2.9.4", "1.36.5")];
        let (resolved, asked) = walked(
            page_of(3),
            "1.36.5",
            Some(2),
            &markers,
            published(&["2.9.4"]),
        );

        let (release, offer) = resolved.unwrap();
        assert_eq!(release.version, "2.9.4");
        assert!(release.url.ends_with("/v2.9.4"));
        assert_eq!(release.bridge_from.as_deref(), Some("1.36.5"));
        assert_eq!(offer, Offer::Bridge);
        assert_eq!(asked, ["2.9.4"]);
    }

    #[test]
    fn a_build_that_isnt_the_bridge_gets_a_notice_at_the_end_of_the_walk() {
        let markers = [("3.9.0", "2.9.4"), ("2.9.4", "1.36.5")];

        // At the marked release without being cut as the bridge.
        let (resolved, _) = walked(page_of(3), "1.36.5", None, &markers, published(&["2.9.4"]));
        let (release, offer) = resolved.unwrap();
        assert_eq!(release.version, "2.9.4");
        assert_eq!(offer, Offer::Notice);

        // Past the marked release, which the next major won't convert from.
        let (resolved, asked) = walked(
            page_of(3),
            "1.36.6",
            Some(2),
            &markers,
            published(&["2.9.4"]),
        );
        let (release, offer) = resolved.unwrap();
        assert_eq!(release.version, "2.9.4");
        assert_eq!(release.bridge_from.as_deref(), Some("1.36.5"));
        assert_eq!(offer, Offer::Notice);
        assert_eq!(asked, ["2.9.4"]);
    }

    #[test]
    fn a_broken_chain_leaves_the_listing_as_it_was() {
        type Markers = &'static [(&'static str, &'static str)];
        type Tags = Vec<(&'static str, Result<Api, String>)>;
        type Break = (&'static str, Markers, fn() -> Tags);

        let whole: Markers = &[("3.9.0", "2.9.4"), ("2.9.4", "1.36.5")];
        let start_bare: Markers = &[("2.9.4", "1.36.5")];
        let hop_bare: Markers = &[("3.9.0", "2.9.4")];
        let candidate: Markers = &[("3.9.0", "2.9.4-rc.1"), ("2.9.4-rc.1", "1.36.5")];

        let breaks: [Break; 9] = [
            ("no marker on the start", start_bare, || {
                published(&["2.9.4"])
            }),
            ("no marker on the hop", hop_bare, || published(&["2.9.4"])),
            ("the hop's fetch fails", whole, Vec::new),
            ("the hop is a draft", whole, || {
                vec![("2.9.4", Ok(listed("v2.9.4", true, false)))]
            }),
            ("the hop answers another tag", whole, || {
                vec![("2.9.4", Ok(listed("v2.9.5", false, false)))]
            }),
            ("the hop is flagged a candidate", whole, || {
                vec![("2.9.4", Ok(listed("v2.9.4", false, true)))]
            }),
            ("the hop names a candidate", candidate, || {
                published(&["2.9.4-rc.1"])
            }),
            ("the own release's fetch fails", whole, || {
                published(&["2.9.4"])
            }),
            ("the own release is a draft", whole, || {
                let mut tags = published(&["2.9.4"]);
                tags.push(("1.36.5", Ok(listed("v1.36.5", true, false))));
                tags
            }),
        ];

        // A page of the far major alone answers nothing, and one with an
        // older own release answers that release, which isn't new.
        let pages: [fn() -> Vec<Api>; 2] = [
            || page_of(3),
            || {
                let mut page = page_of(3);
                page.push(listed("v1.36.0", false, false));
                page
            },
        ];

        for (name, markers, tags) in breaks {
            for page in pages {
                let expected = today(page(), "1.36.4");
                let (resolved, _) = walked(page(), "1.36.4", Some(2), markers, tags());
                assert_eq!(resolved.map(|(r, _)| r.version), expected, "{name}");
            }
        }
        assert_eq!(today(pages[1](), "1.36.4").as_deref(), Some("1.36.0"));
    }

    #[test]
    fn a_marker_that_points_up_or_sideways_ends_the_walk() {
        let breaks: [&[(&str, &str)]; 5] = [
            &[("3.9.0", "3.0.0")],
            &[("3.9.0", "4.0.0")],
            &[("3.9.0", "1.36.5")],
            &[("3.9.0", "2.9.4"), ("2.9.4", "2.0.0")],
            &[("3.9.0", "2.9.4"), ("2.9.4", "3.9.0")],
        ];

        for markers in breaks {
            let tags = published(&["3.0.0", "4.0.0", "2.9.4", "2.0.0", "1.36.5", "3.9.0"]);
            let (resolved, asked) = walked(page_of(3), "1.36.5", Some(2), markers, tags);
            assert!(resolved.is_none(), "{markers:?}");
            assert!(asked.len() <= 1, "{markers:?}: {asked:?}");
        }
    }

    /// A chain from `top`'s newest release down to 1.36.5, one major a hop.
    fn chain_from(top: u64) -> Vec<(String, String)> {
        let mut chain = vec![(format!("{top}.9.0"), format!("{}.9.0", top - 1))];
        for major in (2..top).rev() {
            let from = match major {
                2 => "1.36.5".to_string(),
                _ => format!("{}.9.0", major - 1),
            };
            chain.push((format!("{major}.9.0"), from));
        }
        chain
    }

    #[test]
    fn the_walk_stops_at_its_hop_cap() {
        for (top, reaches) in [(2 + MAX_HOPS, true), (3 + MAX_HOPS, false)] {
            let chain = chain_from(top);
            let markers: Vec<(&str, &str)> = chain
                .iter()
                .map(|(of, from)| (of.as_str(), from.as_str()))
                .collect();
            let hops: Vec<&str> = chain.iter().skip(1).map(|(of, _)| of.as_str()).collect();

            let (resolved, asked) =
                walked(page_of(top), "1.36.5", Some(2), &markers, published(&hops));
            if reaches {
                let (release, offer) = resolved.unwrap();
                assert_eq!(release.version, "2.9.0");
                assert_eq!(offer, Offer::Bridge);
                assert_eq!(asked.len() as u64, MAX_HOPS);
            } else {
                assert!(resolved.is_none());
                assert!(asked.is_empty(), "{asked:?}");
            }
        }
    }

    #[test]
    fn a_listed_next_major_takes_one_hop_as_before() {
        let mut page = next_major_page();
        page.insert(0, listed("v3.0.0", false, false));
        let markers = [("2.9.0", "1.36.5"), ("3.0.0", "2.9.0")];

        let (resolved, asked) = walked(page, "1.36.5", Some(2), &markers, Vec::new());
        let (release, offer) = resolved.unwrap();
        assert_eq!(release.version, "2.9.0");
        assert_eq!(release.bridge_from.as_deref(), Some("1.36.5"));
        assert_eq!(offer, Offer::Bridge);
        assert!(asked.is_empty());

        // An own-major update on the page reads no marker at all.
        let mut page = page_of(3);
        page.push(listed("v1.36.5", false, false));
        let release = resolve(
            page,
            false,
            &Version::new(1, 36, 4),
            |_| panic!("no marker on this path"),
            |_| panic!("no tag fetch on this path"),
        )
        .unwrap();
        assert_eq!(release.version, "1.36.5");
    }

    fn release(version: &str) -> Release {
        Release {
            version: version.to_string(),
            url: String::new(),
            assets: Vec::new(),
            bridge_from: None,
        }
    }

    #[test]
    fn the_launch_download_never_takes_a_major() {
        let current = Version::parse(CURRENT).unwrap();
        let own = release(&format!("{}.999.0", current.major));
        let next = release(&format!("{}.0.0", current.major + 1));
        let next_candidate = release(&format!("{}.0.0-rc.1", current.major + 1));
        let further = release(&format!("{}.0.0", current.major + 2));

        assert!(auto_installs(&own, true, true));
        assert!(!auto_installs(&own, false, true));
        assert!(!auto_installs(&own, true, false));
        for major in [&next, &next_candidate, &further] {
            assert!(major.is_new(), "{}", major.version);
            assert!(!auto_installs(major, true, true), "{}", major.version);
        }
        assert!(!auto_installs(&release(CURRENT), true, true));
    }

    /// A real API answer from 2026-09-05, so a renamed field fails here first.
    const LISTING: &str = r#"[
          {
            "tag_name": "v1.24.0",
            "html_url": "https://github.com/zealsprince/rox/releases/tag/v1.24.0",
            "draft": false,
            "prerelease": false,
            "assets": [
              {
                "name": "rox-v1.24.0-linux-x86_64.tar.gz",
                "browser_download_url": "https://github.com/zealsprince/rox/releases/download/v1.24.0/rox-v1.24.0-linux-x86_64.tar.gz",
                "size": 46561633
              },
              {
                "name": "SHA256SUMS.txt",
                "browser_download_url": "https://github.com/zealsprince/rox/releases/download/v1.24.0/SHA256SUMS.txt",
                "size": 481
              }
            ]
          },
          {
            "tag_name": "v1.23.6",
            "html_url": "https://github.com/zealsprince/rox/releases/tag/v1.23.6",
            "draft": false,
            "prerelease": false,
            "assets": []
          }
        ]"#;

    #[test]
    fn parses_the_listing_as_github_sends_it() {
        let listed: Vec<Api> = serde_json::from_str(LISTING).unwrap();
        let (version, api) = pick(listed, false, &Version::new(1, 0, 0)).unwrap();
        assert_eq!(version.to_string(), "1.24.0");
        assert_eq!(api.assets.len(), 2);
        assert_eq!(api.assets[0].name, "rox-v1.24.0-linux-x86_64.tar.gz");
        assert_eq!(api.assets[0].size, 46561633);
    }
}
