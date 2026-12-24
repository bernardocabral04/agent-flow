//! The Banners (ADR 0028; BAN-2): the daemon alone decides which show and in
//! what order, here, from inputs the compile computed.
//!
//! The stacking order, worst first, and when each shows:
//!
//! 1. **Main down**: live only (built from liveness, BAN-8), while liveness
//!    says main is down: since when, why, "Open in T3" on main's thread, and
//!    `push not sent` while its alarm stands with no push. It shows from the
//!    lapse, before the watchdog raises the alarm. Never on a Finished
//!    effort, whose main is watched only until it finishes (ADR 0020) and is
//!    usually archived in T3 since: it shows merged instead. So Abandon is always
//!    offered on it.
//! 2. **Drill late**: live only, while a Drill late alarm stands and main is
//!    not down; never on a Finished effort. Main down and Drill late never
//!    show together.
//! 3. **Harness unverified**: live only, when liveness says main's harness
//!    runs versions the last Harness verification did not pass on (a newer
//!    T3), naming the versions running (`T3 <version>`) and the versions it
//!    last passed on, as stored (`<harness version>, T3 <version>`; none
//!    for never, or when its last run failed), both composed by
//!    `words::versions_text`. It blocks nothing.
//! 4. **Missing capabilities**: one per Harness whose last verification
//!    found optional capabilities missing, in the Harness's order. Live it
//!    shows from the Environment's last result; scrubbed, only when that
//!    result was already the last at the moment (it holds then).
//! 5. **Merged**: whenever the effort is Finished at the moment compiled,
//!    live or scrubbed; Settle is offered while nothing requires attention.
//! 6. **History**: scrubbed only, the moment shown under the Scrubber.
//!
//! A Legacy effort is never live, so it has no liveness Banner and no
//! History (its live view and a scrubbed one cannot be told apart): only
//! merged, without Settle (it is already on the Settled shelf).
//!
//! Ticket 51 fills liveness; ticket 64 fills `push not sent`, and ticket 65
//! the Harness results and the T3 version.

use agent_flow_schema::model::{Alarm, AlarmKind, Banner, Finished, Liveness, WebLink};
use agent_flow_schema::vocab::{EpochMs, Line};
use agent_flow_schema::words::versions_text;

use crate::compile::HarnessResult;
use crate::liveness::MainDown;

/// What the Banners are decided from.
#[derive(Debug, Clone, Copy)]
pub struct BannerInputs<'a> {
    /// Compiled live; scrubbed, only a Banner that holds at the moment shows.
    pub live: bool,
    /// The moment compiled.
    pub at: EpochMs,
    /// The effort's merge, when it is Finished at the moment.
    pub finished: Option<&'a Finished>,
    /// A Legacy effort.
    pub legacy: bool,
    /// Main down, live only.
    pub main_down: Option<&'a MainDown>,
    /// The standing alarm, live only.
    pub alarm: Option<&'a Alarm>,
    /// "Open in T3" on main's thread.
    pub main_t3: Option<&'a WebLink>,
    /// The model's liveness, live only: main's harness and the versions running.
    pub liveness: Option<&'a Liveness>,
    /// The Environment's last Harness verification, per Harness.
    pub harness: &'a [HarnessResult],
    /// Nothing requires attention (Settle is offered on the merged Banner).
    pub attention_empty: bool,
}

/// The Banners, in stacking order. Pure.
pub fn banners(inputs: &BannerInputs<'_>) -> Vec<Banner> {
    let mut out = Vec::new();
    let live = inputs.live && !inputs.legacy;
    // Main down and Drill late: live, and never on a Finished effort.
    let watched = live && inputs.finished.is_none();
    let push_not_sent = |kind: AlarmKind| {
        inputs
            .alarm
            .filter(|a| a.kind == kind)
            .and_then(|a| a.push_not_sent.clone())
    };
    if let Some(down) = inputs.main_down.filter(|_| watched) {
        out.push(Banner::MainDown {
            since: down.since,
            reason: down.reason,
            t3: inputs.main_t3.cloned(),
            push_not_sent: push_not_sent(AlarmKind::MainDown),
            abandon_offered: true,
        });
    } else if let Some(alarm) = inputs
        // A Drill late alarm always names its rule (only Main down's is null).
        .alarm
        .filter(|a| watched && a.kind == AlarmKind::DrillLate)
        && let Some(rule) = alarm.rule
    {
        out.push(Banner::DrillLate {
            rule,
            since: alarm.since,
            reason: alarm.reason.clone(),
            t3: inputs.main_t3.cloned(),
            push_not_sent: alarm.push_not_sent.clone(),
        });
    }
    if let Some(check) = inputs
        .liveness
        .filter(|_| live)
        .and_then(|l| l.harness.as_ref())
        .filter(|h| !h.verified)
        && let Some(running) = &check.running
    {
        out.push(Banner::HarnessUnverified {
            harness: check.harness,
            running: running.clone(),
            verified: inputs
                .harness
                .iter()
                .find(|r| r.harness == check.harness && r.passed)
                .and_then(|r| {
                    Line::try_from(versions_text(
                        Some(r.harness_version.as_str()),
                        r.t3_version.as_str(),
                    ))
                    .ok()
                }),
        });
    }
    let mut missing: Vec<&HarnessResult> = inputs
        .harness
        .iter()
        .filter(|r| !inputs.legacy && !r.missing.is_empty() && (live || r.at <= inputs.at))
        .collect();
    missing.sort_by_key(|r| r.harness);
    out.extend(missing.into_iter().map(|r| Banner::MissingCapabilities {
        harness: r.harness,
        capabilities: r.missing.clone(),
    }));
    if let Some(finished) = inputs.finished {
        out.push(Banner::Merged {
            at: finished.at,
            url: finished.url.clone(),
            settle_offered: inputs.attention_empty && !inputs.legacy,
        });
    }
    if !live && !inputs.legacy {
        out.push(Banner::History { at: inputs.at });
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use agent_flow_schema::model::{
        AlarmRule, BannerKind, CapabilityId, HarnessCheck, MainDownReason, MissingCapability,
    };
    use agent_flow_schema::vocab::{Harness, HttpsUrl, Line};
    use serde_json::json;

    use super::*;

    fn line(text: &str) -> Line {
        Line::try_from(text).unwrap()
    }

    fn alarm(kind: AlarmKind, push_not_sent: Option<&str>) -> Alarm {
        Alarm {
            kind,
            rule: (kind == AlarmKind::DrillLate).then_some(AlarmRule::Ring),
            since: EpochMs(5),
            reason: line("no turn 5 minutes after a ring"),
            push_not_sent: push_not_sent.map(line),
        }
    }

    fn result(harness: Harness, at: u64, passed: bool, missing: &[&str]) -> HarnessResult {
        HarnessResult {
            harness,
            at: EpochMs(at),
            harness_version: line("2.1.5"),
            t3_version: line("0.1.15"),
            passed,
            missing: missing
                .iter()
                .map(|id| MissingCapability {
                    id: CapabilityId::try_from(*id).unwrap(),
                    capability: line("steering a running Sub-session"),
                    lost: line("a message to a room waits for its next turn"),
                })
                .collect(),
        }
    }

    fn liveness(running: Option<&str>, verified: bool) -> Liveness {
        Liveness {
            t3_answers: true,
            linked: true,
            main_live: true,
            main_down_since: None,
            harness: Some(HarnessCheck {
                harness: Harness::ClaudeT3,
                running: running.map(line),
                verified,
            }),
        }
    }

    /// What a case gives the Banners.
    #[derive(Default)]
    struct Case {
        scrubbed: bool,
        legacy: bool,
        finished: bool,
        attention: bool,
        down: bool,
        alarm: Option<Alarm>,
        liveness: Option<Liveness>,
        harness: Vec<HarnessResult>,
    }

    fn run(case: &Case) -> Vec<Banner> {
        let finished = Finished {
            at: EpochMs(8),
            url: HttpsUrl::try_from("https://github.com/o/r/pull/7").unwrap(),
        };
        let down = MainDown {
            since: EpochMs(3),
            reason: MainDownReason::T3Silent,
        };
        let t3: WebLink = serde_json::from_value(json!("https://t3.example/t/t-main")).unwrap();
        banners(&BannerInputs {
            live: !case.scrubbed,
            at: EpochMs(10),
            finished: case.finished.then_some(&finished),
            legacy: case.legacy,
            main_down: case.down.then_some(&down),
            alarm: case.alarm.as_ref(),
            main_t3: Some(&t3),
            liveness: case.liveness.as_ref(),
            harness: &case.harness,
            attention_empty: !case.attention,
        })
    }

    /// `banners()` pushes in the stacking order its module doc states:
    /// Main down, Drill late, Harness unverified, missing capabilities,
    /// merged, then history under the Scrubber; Main down and Drill late
    /// never together, and neither on a Finished effort; a liveness Banner
    /// only live (BAN-8); merged alone on a Legacy effort. Ported from matt-board's test/seam1/09-attention.test.ts ("a
    /// live effort on a verified CLI carries no banner", "the scrubbed set …
    /// and nothing offline or Main-down", "a CLI newer than the verified
    /// list gives the harness-unverified banner, and Main down none").
    #[test]
    fn the_banners_stack_in_order() {
        use BannerKind::{
            DrillLate, HarnessUnverified, History, MainDown as Down, Merged, MissingCapabilities,
        };
        let table: Vec<(&str, Case, Vec<BannerKind>)> = vec![
            ("live, all well", Case::default(), vec![]),
            (
                "Main down from the lapse, before any alarm",
                Case {
                    down: true,
                    ..Case::default()
                },
                vec![Down],
            ),
            (
                "Main down and Drill late never together",
                Case {
                    down: true,
                    alarm: Some(alarm(AlarmKind::DrillLate, None)),
                    ..Case::default()
                },
                vec![Down],
            ),
            (
                "Drill late while main is live",
                Case {
                    alarm: Some(alarm(AlarmKind::DrillLate, None)),
                    ..Case::default()
                },
                vec![DrillLate],
            ),
            (
                "every live Banner at once, in order",
                Case {
                    down: true,
                    liveness: Some(liveness(Some("2.1.9"), false)),
                    harness: vec![
                        result(Harness::CodexT3, 2, true, &["CAP-2"]),
                        result(Harness::ClaudeT3, 2, true, &["CAP-1"]),
                    ],
                    ..Case::default()
                },
                vec![
                    Down,
                    HarnessUnverified,
                    MissingCapabilities,
                    MissingCapabilities,
                ],
            ),
            (
                "Finished with main down: merged only",
                Case {
                    down: true,
                    finished: true,
                    alarm: Some(alarm(AlarmKind::MainDown, None)),
                    ..Case::default()
                },
                vec![Merged],
            ),
            (
                "Finished never shows Drill late",
                Case {
                    finished: true,
                    alarm: Some(alarm(AlarmKind::DrillLate, None)),
                    ..Case::default()
                },
                vec![Merged],
            ),
            (
                "a verified harness, and a result with nothing missing",
                Case {
                    liveness: Some(liveness(Some("2.1.5"), true)),
                    harness: vec![result(Harness::ClaudeT3, 2, true, &[])],
                    ..Case::default()
                },
                vec![],
            ),
            (
                "the reach does not say what runs: no Harness unverified",
                Case {
                    liveness: Some(liveness(None, false)),
                    ..Case::default()
                },
                vec![],
            ),
            (
                "scrubbed: no liveness Banner, whatever is passed; history last",
                Case {
                    scrubbed: true,
                    down: true,
                    alarm: Some(alarm(AlarmKind::DrillLate, None)),
                    liveness: Some(liveness(Some("2.1.9"), false)),
                    finished: true,
                    ..Case::default()
                },
                vec![Merged, History],
            ),
            (
                "scrubbed: a missing capability only from a result already the last then",
                Case {
                    scrubbed: true,
                    harness: vec![
                        result(Harness::ClaudeT3, 10, true, &["CAP-1"]),
                        result(Harness::CodexT3, 11, true, &["CAP-2"]),
                    ],
                    ..Case::default()
                },
                vec![MissingCapabilities, History],
            ),
            (
                "Legacy: merged alone, whatever else is passed",
                Case {
                    legacy: true,
                    scrubbed: true,
                    finished: true,
                    down: true,
                    harness: vec![result(Harness::ClaudeT3, 2, true, &["CAP-1"])],
                    ..Case::default()
                },
                vec![Merged],
            ),
            (
                "Legacy, not Finished: none",
                Case {
                    legacy: true,
                    scrubbed: true,
                    ..Case::default()
                },
                vec![],
            ),
        ];
        for (row, case, expected) in table {
            let got: Vec<BannerKind> = run(&case).iter().map(Banner::kind).collect();
            assert_eq!(got, expected, "{row}");
        }
    }

    /// Each Banner carries what the page draws: Main down its since, reason,
    /// main's T3 link, its alarm's `push not sent` and whether Abandon is
    /// offered; Drill late its rule and reason; Harness unverified the
    /// versions running and the ones last passed on (none for never or a
    /// failed run); merged whether Settle is offered.
    #[test]
    fn each_banner_carries_what_the_page_draws() {
        let table: Vec<(&str, Case, serde_json::Value)> = vec![
            (
                "Main down under its alarm, push not sent",
                Case {
                    down: true,
                    alarm: Some(alarm(AlarmKind::MainDown, Some("no Pushover keys"))),
                    ..Case::default()
                },
                json!([{ "kind": "main-down", "since": 3, "reason": "t3-silent",
                    "t3": "https://t3.example/t/t-main", "pushNotSent": "no Pushover keys",
                    "abandonOffered": true }]),
            ),
            (
                "a Finished effort with main down shows merged alone, no Settle while an item waits",
                Case {
                    down: true,
                    finished: true,
                    attention: true,
                    ..Case::default()
                },
                json!([
                    { "kind": "merged", "at": 8, "url": "https://github.com/o/r/pull/7",
                      "settleOffered": false }
                ]),
            ),
            (
                "Drill late",
                Case {
                    alarm: Some(alarm(AlarmKind::DrillLate, Some("quiet hours"))),
                    ..Case::default()
                },
                json!([{ "kind": "drill-late", "rule": "ring", "since": 5,
                    "reason": "no turn 5 minutes after a ring", "t3": "https://t3.example/t/t-main",
                    "pushNotSent": "quiet hours" }]),
            ),
            (
                "Harness unverified, last passed on 2.1.5 and T3 0.1.15",
                Case {
                    liveness: Some(liveness(Some("T3 0.1.16"), false)),
                    harness: vec![result(Harness::ClaudeT3, 2, true, &[])],
                    ..Case::default()
                },
                json!([{ "kind": "harness-unverified", "harness": "claude-t3", "running": "T3 0.1.16",
                    "verified": "2.1.5, T3 0.1.15" }]),
            ),
            (
                "Harness unverified, its last run failed",
                Case {
                    liveness: Some(liveness(Some("T3 0.1.15"), false)),
                    harness: vec![result(Harness::ClaudeT3, 2, false, &[])],
                    ..Case::default()
                },
                json!([{ "kind": "harness-unverified", "harness": "claude-t3", "running": "T3 0.1.15",
                    "verified": null }]),
            ),
            (
                "missing capabilities",
                Case {
                    harness: vec![result(Harness::CodexT3, 2, true, &["CAP-3"])],
                    ..Case::default()
                },
                json!([{ "kind": "missing-capabilities", "harness": "codex-t3", "capabilities": [
                    { "id": "CAP-3", "capability": "steering a running Sub-session",
                      "lost": "a message to a room waits for its next turn" }
                ] }]),
            ),
            (
                "missing capabilities in the Harness's order",
                Case {
                    harness: vec![
                        result(Harness::CodexT3, 2, true, &["CAP-3"]),
                        result(Harness::ClaudeT3, 2, true, &["CAP-1"]),
                    ],
                    ..Case::default()
                },
                json!([
                    { "kind": "missing-capabilities", "harness": "claude-t3", "capabilities": [
                        { "id": "CAP-1", "capability": "steering a running Sub-session",
                          "lost": "a message to a room waits for its next turn" }
                    ] },
                    { "kind": "missing-capabilities", "harness": "codex-t3", "capabilities": [
                        { "id": "CAP-3", "capability": "steering a running Sub-session",
                          "lost": "a message to a room waits for its next turn" }
                    ] }
                ]),
            ),
            (
                "a Legacy effort's merged offers no Settle",
                Case {
                    legacy: true,
                    finished: true,
                    scrubbed: true,
                    ..Case::default()
                },
                json!([{ "kind": "merged", "at": 8, "url": "https://github.com/o/r/pull/7",
                    "settleOffered": false }]),
            ),
            (
                "merged with nothing waiting offers Settle; history at the moment",
                Case {
                    finished: true,
                    scrubbed: true,
                    ..Case::default()
                },
                json!([
                    { "kind": "merged", "at": 8, "url": "https://github.com/o/r/pull/7",
                      "settleOffered": true },
                    { "kind": "history", "at": 10 }
                ]),
            ),
        ];
        for (row, case, expected) in table {
            let got = serde_json::to_value(run(&case)).unwrap();
            assert_eq!(got, expected, "{row}");
        }
    }
}
