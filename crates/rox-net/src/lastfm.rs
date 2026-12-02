//! The signed audioscrobbler API: request signing, the one call that sends
//! it, and the connect flow's state. Libre.fm serves the same protocol, so
//! the call takes its root as an argument. The unsigned public-profile
//! reads the imports use live in [`user`].

use std::collections::BTreeMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

pub mod keys;
pub mod user;

/// Whether this build has its own api identity.
// Clippy const-evals the baked pair and calls this a constant condition.
// That's the point: which build am I?
#[allow(clippy::const_is_empty)]
pub fn has_builtin_keys() -> bool {
    !keys::API_KEY.is_empty() && !keys::API_SECRET.is_empty()
}

const API_ROOT: &str = "https://ws.audioscrobbler.com/2.0/";

/// Last.fm's code for a key whose owner has no Pro subscription. Every
/// method but the four a scrobbler needs (`track.scrobble`,
/// `track.updateNowPlaying`, `auth.getSession`, `auth.getToken`) answers
/// with it.
const PRO_REQUIRED: i64 = 33;

static PRO_REFUSED: AtomicBool = AtomicBool::new(false);

/// Whether Last.fm last refused a read because the key in use has no Pro
/// behind it. False until some read has been tried this run. The settings
/// pages read it to say why counts, loves and imports come back empty.
pub fn pro_refused() -> bool {
    PRO_REFUSED.load(Ordering::Relaxed)
}

/// What a response says about the key: Some(true) for the Pro refusal,
/// Some(false) for an answer, None for any other error, which says nothing
/// either way. Last.fm sends the code as a number or as a string.
fn pro_verdict(body: &serde_json::Value) -> Option<bool> {
    let Some(error) = body.get("error") else {
        return Some(false);
    };
    let code = error
        .as_i64()
        .or_else(|| error.as_str().and_then(|code| code.parse().ok()));

    (code == Some(PRO_REQUIRED)).then_some(true)
}

/// Every Last.fm read hands its parsed response here. Not for a scrobble's
/// response: those succeed without Pro and would clear the mark.
pub fn note_answer(body: &serde_json::Value) {
    match pro_verdict(body) {
        Some(true) => note_pro_refused(),
        Some(false) => PRO_REFUSED.store(false, Ordering::Relaxed),
        None => {}
    }
}

fn note_pro_refused() {
    PRO_REFUSED.store(true, Ordering::Relaxed);
}

/// What Last.fm made of a key and secret the user typed in.
#[derive(Debug, PartialEq, Eq)]
pub enum PairCheck {
    Accepted,
    /// Unknown, or suspended by Last.fm.
    BadKey,
    /// The key is known and the secret doesn't sign for it.
    BadSecret,
}

/// Ask Last.fm about an api key and shared secret together, with one signed
/// `auth.getToken`. That method is one of the four a key without Pro may
/// still call, so this answers the same with or without a subscription.
pub fn check_pair(key: &str, secret: &str) -> Result<PairCheck, String> {
    let params = BTreeMap::from([("api_key".to_string(), key.trim().to_string())]);

    match call("auth.getToken", secret.trim(), params) {
        Ok(_) => Ok(PairCheck::Accepted),
        Err(error) => pair_verdict(error),
    }
}

/// 10 is an unknown key and 26 a suspended one, 13 a signature that doesn't
/// match, which with a known key means the secret.
fn pair_verdict(error: ApiError) -> Result<PairCheck, String> {
    match error.code {
        Some(10 | 26) => Ok(PairCheck::BadKey),
        Some(13) => Ok(PairCheck::BadSecret),
        _ => Err(error.message),
    }
}

/// `ROX_LASTFM_API_ROOT` overrides the root in debug builds only, for
/// testing imports against a stand-in server. Release builds never read it.
pub fn api_root() -> String {
    override_root().unwrap_or_else(|| API_ROOT.to_string())
}

#[cfg(debug_assertions)]
fn override_root() -> Option<String> {
    std::env::var("ROX_LASTFM_API_ROOT")
        .ok()
        .filter(|root| !root.is_empty())
}

#[cfg(not(debug_assertions))]
fn override_root() -> Option<String> {
    None
}

/// md5 over the params sorted by name, name-value concatenated, secret appended.
fn sign(params: &BTreeMap<String, String>, secret: &str) -> String {
    let mut base = String::new();
    for (name, value) in params {
        base.push_str(name);
        base.push_str(value);
    }
    base.push_str(secret);
    format!("{:x}", md5::compute(base.as_bytes()))
}

pub struct ApiError {
    code: Option<i64>,
    message: String,
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl ApiError {
    /// Transport failures and Last.fm's service-side codes (8 operation
    /// failed, 11/16 down or busy, 29 rate limit) are worth retrying.
    pub fn retryable(&self) -> bool {
        match self.code {
            None => true,
            Some(code) => matches!(code, 8 | 11 | 16 | 29),
        }
    }

    pub fn code(&self) -> Option<i64> {
        self.code
    }

    /// Code 9: the stored session is dead for this build (revoked, or minted
    /// under another api key).
    pub fn session_rejected(&self) -> bool {
        self.code == Some(9)
    }
}

pub fn call(
    method: &str,
    secret: &str,
    params: BTreeMap<String, String>,
) -> Result<serde_json::Value, ApiError> {
    let answer = call_at(&api_root(), method, secret, params);
    // Only the refusal is noted here. A success may be a scrobble's, which
    // says nothing about Pro.
    if let Err(error) = &answer
        && error.code == Some(PRO_REQUIRED)
    {
        note_pro_refused();
    }

    answer
}

/// [`call`] against any host that speaks the protocol.
pub fn call_at(
    root: &str,
    method: &str,
    secret: &str,
    mut params: BTreeMap<String, String>,
) -> Result<serde_json::Value, ApiError> {
    params.insert("method".into(), method.into());
    let sig = sign(&params, secret);
    params.insert("api_sig".into(), sig);
    params.insert("format".into(), "json".into());
    let pairs: Vec<(&str, &str)> = params
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    // No code means the request never landed, which is retryable.
    let transport = |message: String| ApiError {
        code: None,
        message,
    };
    // A status failure still carries a JSON error body. The shared agent's
    // timeout matters: a bare ureq::post can hang the connect flow forever.
    let text = match crate::providers::agent().post(root).send_form(&pairs) {
        Ok(response) => response
            .into_string()
            .map_err(|e| transport(e.to_string()))?,
        Err(ureq::Error::Status(_, response)) => response
            .into_string()
            .map_err(|e| transport(e.to_string()))?,
        Err(e) => return Err(transport(crate::providers::net_reason(&e))),
    };
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| transport(e.to_string()))?;
    if let Some(code) = value.get("error") {
        let message = value
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("unknown api error");
        return Err(ApiError {
            code: code.as_i64(),
            message: message.to_string(),
        });
    }
    Ok(value)
}

/// Where the connect flow stands. Connected isn't a phase: a session filed
/// under this build's api key is.
#[derive(Clone, PartialEq)]
pub enum AuthPhase {
    Idle,
    Requesting,
    Waiting(String),
    Confirming,
    /// Last.fm refused the held session. Not `Failed`: the fix is a reconnect.
    Rejected,
    Failed(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pair_check_names_the_half_that_was_wrong() {
        let api = |code: i64| ApiError {
            code: Some(code),
            message: "api said no".to_string(),
        };

        assert_eq!(pair_verdict(api(10)), Ok(PairCheck::BadKey));
        assert_eq!(pair_verdict(api(26)), Ok(PairCheck::BadKey));
        assert_eq!(pair_verdict(api(13)), Ok(PairCheck::BadSecret));
        assert_eq!(pair_verdict(api(11)), Err("api said no".to_string()));
    }

    #[test]
    fn only_code_33_reads_as_the_pro_refusal() {
        let body = |text: &str| serde_json::from_str::<serde_json::Value>(text).unwrap();

        // The real envelope, from a key whose owner isn't subscribed.
        let refused = body(
            r#"{"error":33,"message":"Pro Required - The owner of this API key must have an active Pro subscription to call this method"}"#,
        );
        assert_eq!(pro_verdict(&refused), Some(true));
        assert_eq!(pro_verdict(&body(r#"{"error":"33"}"#)), Some(true));

        // An answer clears the mark. Another error leaves it as it was.
        assert_eq!(pro_verdict(&body(r#"{"artist":{}}"#)), Some(false));
        assert_eq!(
            pro_verdict(&body(r#"{"error":6,"message":"not found"}"#)),
            None
        );
        assert_eq!(pro_verdict(&body(r#"{"error":29}"#)), None);
    }

    #[test]
    fn only_service_side_failures_are_worth_another_try() {
        let api = |code: i64| ApiError {
            code: Some(code),
            message: "api said no".to_string(),
        };
        assert!(
            ApiError {
                code: None,
                message: "no connection".to_string(),
            }
            .retryable()
        );
        assert!(api(11).retryable(), "service offline");
        assert!(api(16).retryable(), "temporarily unavailable");
        assert!(api(29).retryable(), "rate limited");
        assert!(!api(9).retryable(), "invalid session, and it stays invalid");
        assert!(!api(6).retryable(), "a track Last.fm can't name");
    }

    #[test]
    fn only_code_nine_condemns_the_session() {
        let api = |code: Option<i64>| ApiError {
            code,
            message: "api said no".to_string(),
        };
        assert!(api(Some(9)).session_rejected());
        assert!(
            !api(Some(6)).session_rejected(),
            "the track, not the session"
        );
        assert!(
            !api(None).session_rejected(),
            "offline says nothing about it"
        );
    }
}
