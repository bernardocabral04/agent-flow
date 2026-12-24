//! What a push carries and the named defaults the push plan uses (PSH-1,
//! PSH-5; ADR 0020, 0035). The compiler's pure `plan_pushes` decides which
//! pushes go; the daemon's senders only send.
//!
//! A Web Push payload is one type, [`PushPayload`], exported for the
//! service worker. A Normal push carries the Card's title ([`normal`]). An
//! Emergency push's text is built only from the effort's title, a one-line
//! reason and the link, never from a Card ([`emergency`]).

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::InvalidValue;
use crate::model::model_text;
use crate::vocab::{HttpsUrl, Line};

// ---------------------------------------------------------------------------
// The named defaults (spec "Named defaults")

/// Alarms that start within this share one push (ADR 0020).
pub const PUSH_GATHERING: Duration = Duration::from_secs(2 * 60);
/// A hard stop, Consent ask, Secret Card or alarm unseen this long becomes
/// Emergency (ADR 0020, 0035).
pub const EMERGENCY_AFTER: Duration = Duration::from_secs(30 * 60);
/// An alarm that clears and returns within this is the same alarm: it is
/// not pushed again (ADR 0020).
pub const SAME_ALARM: Duration = Duration::from_secs(30 * 60);
/// Nothing is pushed this long after a daemon start (ADR 0020).
pub const DAEMON_START_GRACE: Duration = Duration::from_secs(3 * 60);

// ---------------------------------------------------------------------------
// The payload

model_text! {
    /// A page path a push opens: `/` then the path, one line, at most 2048
    /// characters, never another origin (`//…`).
    PageLink => validate_page_link
}

fn validate_page_link(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a page link";
    if text.is_empty() {
        return Err(InvalidValue::Empty { what: WHAT });
    }
    if text.chars().count() > 2048 {
        return Err(InvalidValue::TooLong {
            what: WHAT,
            max: 2048,
        });
    }
    let ok = text.starts_with('/')
        && !text.starts_with("//")
        && !text
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '\\');
    if ok {
        Ok(())
    } else {
        Err(InvalidValue::shape(
            WHAT,
            "a path on the page's own origin",
            text,
        ))
    }
}

/// A Web Push payload (PSH-5), as the service worker shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct PushPayload {
    /// The notification's title.
    pub title: Line,
    /// Its body.
    pub body: Line,
    /// The page path it opens.
    pub link: PageLink,
}

/// A Normal push: the Card's title, under its effort's title.
pub fn normal(card_title: &Line, effort_title: &Line, link: PageLink) -> PushPayload {
    PushPayload {
        title: card_title.clone(),
        body: effort_title.clone(),
        link,
    }
}

/// An Emergency push: built only from the effort's title, a one-line
/// reason and the link, never from a Card (ADR 0035).
pub fn emergency(effort_title: &Line, reason: &Line, link: PageLink) -> PushPayload {
    PushPayload {
        title: effort_title.clone(),
        body: reason.clone(),
        link,
    }
}

// ---------------------------------------------------------------------------
// A device's push settings (the `push-settings` route)

model_text! {
    /// A base64url value with no padding, at most 4096 characters: a
    /// subscription's key, a JWK coordinate.
    B64Url => validate_b64url
}

fn validate_b64url(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a base64url value";
    if text.is_empty() {
        return Err(InvalidValue::Empty { what: WHAT });
    }
    if text.len() > 4096 {
        return Err(InvalidValue::TooLong {
            what: WHAT,
            max: 4096,
        });
    }
    if text
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        Ok(())
    } else {
        Err(InvalidValue::Rule {
            what: WHAT,
            rule: "base64url with no padding",
        })
    }
}

/// A Web Push subscription's keys.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PushKeys {
    /// The subscription's public key.
    pub p256dh: B64Url,
    /// Its auth secret.
    pub auth: B64Url,
}

impl fmt::Debug for PushKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PushKeys(…)")
    }
}

/// A device's Web Push subscription, as the browser gives it. Neither its
/// endpoint nor its keys reach a log, a response or a Record (PSH-4).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PushSubscription {
    /// The push service's endpoint.
    pub endpoint: HttpsUrl,
    /// Its keys.
    pub keys: PushKeys,
}

impl fmt::Debug for PushSubscription {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PushSubscription(…)")
    }
}

model_text! {
    /// A time of day, `HH:MM` on the 24-hour clock.
    ClockTime => validate_clock_time
}

fn validate_clock_time(text: &str) -> Result<(), InvalidValue> {
    let ok = match text.as_bytes() {
        [h1, h2, b':', m1, m2] if [h1, h2, m1, m2].iter().all(|b| b.is_ascii_digit()) => {
            let hours = (h1 - b'0') * 10 + (h2 - b'0');
            let minutes = (m1 - b'0') * 10 + (m2 - b'0');
            hours < 24 && minutes < 60
        }
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err(InvalidValue::shape(
            "a time of day",
            "HH:MM from 00:00 to 23:59",
            text,
        ))
    }
}

model_text! {
    /// An IANA time zone, as the device names it (`Europe/Lisbon`), one the
    /// bundled zone database holds.
    ZoneName => validate_zone_name
}

fn validate_zone_name(text: &str) -> Result<(), InvalidValue> {
    const WHAT: &str = "a time zone";
    if text.is_empty() {
        return Err(InvalidValue::Empty { what: WHAT });
    }
    if text.len() > 64 {
        return Err(InvalidValue::TooLong {
            what: WHAT,
            max: 64,
        });
    }
    if jiff::tz::TimeZone::get(text).is_ok() {
        Ok(())
    } else {
        Err(InvalidValue::shape(
            WHAT,
            "an IANA time zone like Europe/Lisbon",
            text,
        ))
    }
}

/// A device's quiet hours (ADR 0035): they hold its Normal pushes, from
/// `from` to `to` in its own zone, crossing midnight when `to` is earlier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct QuietHours {
    /// When they start.
    pub from: ClockTime,
    /// When they end.
    pub to: ClockTime,
    /// The device's zone.
    pub zone: ZoneName,
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use serde_json::json;

    use super::*;

    fn line(text: &str) -> Line {
        Line::try_from(text).unwrap()
    }

    /// A Normal push names the Card under its effort; an Emergency names
    /// only the effort and the reason (PSH-5).
    #[test]
    fn payloads_carry_title_body_and_link() {
        let link = PageLink::try_from("/e/agent-flow/rooms/04").unwrap();
        assert_eq!(
            serde_json::to_value(normal(
                &line("Which store?"),
                &line("Agent flow"),
                link.clone()
            ))
            .unwrap(),
            json!({ "title": "Which store?", "body": "Agent flow", "link": "/e/agent-flow/rooms/04" })
        );
        assert_eq!(
            serde_json::to_value(emergency(
                &line("Agent flow"),
                &line("Main down for 30m"),
                link
            ))
            .unwrap(),
            json!({ "title": "Agent flow", "body": "Main down for 30m", "link": "/e/agent-flow/rooms/04" })
        );
    }

    #[test]
    fn push_newtypes_validate() {
        let rows: [(&str, bool, bool); 8] = [
            // text, a page link, a clock time
            ("/", true, false),
            ("/e/x?y=1#z", true, false),
            ("//evil.example/x", false, false),
            ("https://evil.example", false, false),
            ("/a b", false, false),
            ("00:00", false, true),
            ("23:59", false, true),
            ("24:00", false, false),
        ];
        for (text, link, clock) in rows {
            assert_eq!(PageLink::try_from(text).is_ok(), link, "{text}");
            assert_eq!(ClockTime::try_from(text).is_ok(), clock, "{text}");
        }
        for bad in ["7:00", "07:60", "07-00", ""] {
            assert!(ClockTime::try_from(bad).is_err(), "{bad}");
        }
        assert!(ZoneName::try_from("Europe/Lisbon").is_ok());
        assert!(ZoneName::try_from("UTC").is_ok());
        for bad in ["", "Mars/Olympus", "../../etc/passwd"] {
            assert!(ZoneName::try_from(bad).is_err(), "{bad}");
        }
        assert!(B64Url::try_from("BNcRdreALRFX_-0a").is_ok());
        assert!(B64Url::try_from("abc=").is_err());
    }

    /// A subscription's endpoint and keys never reach a log.
    #[test]
    fn a_subscription_prints_nothing() {
        let sub: PushSubscription = serde_json::from_value(json!({
            "endpoint": "https://push.example/SECRET",
            "keys": { "p256dh": "SECRETKEY", "auth": "SECRETAUTH" },
        }))
        .unwrap();
        assert_eq!(format!("{sub:?}"), "PushSubscription(…)");
        assert_eq!(format!("{:?}", sub.keys), "PushKeys(…)");
    }

    #[test]
    fn named_defaults() {
        assert_eq!(PUSH_GATHERING.as_secs(), 120);
        assert_eq!(EMERGENCY_AFTER.as_secs(), 1800);
        assert_eq!(SAME_ALARM.as_secs(), 1800);
        assert_eq!(DAEMON_START_GRACE.as_secs(), 180);
    }
}
