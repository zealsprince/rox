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

/// The list rather than the "latest" endpoint, which hides prereleases. The
/// API's largest page, so a build still finds its own major's newest release
/// after the next major has published many.
const RELEASES: &str = "https://api.github.com/repos/zealsprince/rox/releases?per_page=100";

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
            let release = Release {
                version: cache.latest.clone(),
                url: cache.url.clone(),
                assets: Vec::new(),
            };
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
        offer_for(&self.version, CURRENT, BRIDGE_TO)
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
    let text = agent()
        .get(RELEASES)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    let listed: Vec<Api> = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let current = Version::parse(CURRENT).map_err(|e| e.to_string())?;
    let (version, api) = pick(listed, wants_prereleases(&Settings::load()), &current)
        .ok_or_else(|| "no published release carries a version tag".to_string())?;
    Ok(Release {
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
    })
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
        .filter(|api| !api.draft)
        .filter_map(|api| {
            let version = Version::parse(api.tag_name.trim_start_matches('v')).ok()?;
            let prerelease = api.prerelease || !version.pre.is_empty();
            (include_prereleases || !prerelease).then_some((version, api))
        })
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

/// None-safe like [`is_newer`]: a version that doesn't parse is an
/// [`Offer::Update`], which [`Release::is_new`] then keeps from showing.
fn offer_for(latest: &str, current: &str, bridge: Option<u64>) -> Offer {
    let (Ok(latest), Ok(current)) = (Version::parse(latest), Version::parse(current)) else {
        return Offer::Update;
    };

    if latest.major <= current.major {
        Offer::Update
    } else if latest.major == current.major + 1 && bridge == Some(latest.major) {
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
        assert_eq!(offer_for("1.36.5", "1.36.4", Some(2)), Offer::Update);
        assert_eq!(offer_for("2.0.0", "1.36.5", Some(2)), Offer::Bridge);
        assert_eq!(offer_for("2.0.0-rc.1", "1.36.5", Some(2)), Offer::Bridge);
        assert_eq!(offer_for("2.0.0", "1.36.5", None), Offer::Notice);
        assert_eq!(offer_for("3.0.0", "1.36.5", Some(2)), Offer::Notice);
        assert_eq!(offer_for("3.0.0", "1.36.5", Some(3)), Offer::Notice);
        assert_eq!(offer_for("3.0.0", "2.9.0", None), Offer::Notice);
        assert_eq!(offer_for("nightly", "1.36.5", Some(2)), Offer::Update);
    }

    fn release(version: &str) -> Release {
        Release {
            version: version.to_string(),
            url: String::new(),
            assets: Vec::new(),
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
    #[test]
    fn parses_the_listing_as_github_sends_it() {
        let text = r#"[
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
        let listed: Vec<Api> = serde_json::from_str(text).unwrap();
        let (version, api) = pick(listed, false, &Version::new(1, 0, 0)).unwrap();
        assert_eq!(version.to_string(), "1.24.0");
        assert_eq!(api.assets.len(), 2);
        assert_eq!(api.assets[0].name, "rox-v1.24.0-linux-x86_64.tar.gz");
        assert_eq!(api.assets[0].size, 46561633);
    }
}
