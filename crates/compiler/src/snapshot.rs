//! The snapshot `agent-flow show` prints: the effort as the Board shows it,
//! as text (VRB-13: built over the live model), with one `banner_text` arm
//! per Banner kind (BAN-7). The words that name a thing come from the model
//! or `words.rs` (CHIP-10): the Banner titles, the state words and texts,
//! main's live line, the ETA text, the chips. The connective words that only
//! `show` prints (the `<what>:` keys, "waited", "stopped by ask", "room",
//! "drill", "asks main", an ask's "closed" and "answered, not recorded
//! yet") are this file's own.
//!
//! One fact per line, `<what>: <text>`, in the effort page's order (the
//! Banners, "Main asks you", the Status band and main's live line, then the
//! graph), each part joined by ` · `:
//!
//! ```text
//! effort: <id> · <effort name>
//! environment: <Environment | none>
//! phase: <effort phase>[ · matt-board][ · abandoned][ · settled]
//! banner: <banner_text>                one per Banner, in stacking order; or `banners: none`
//! ask: <n> · <kind> · <ticket | every dispatch> · <status> · <title>
//!                                      one per ask, open first; or `asks: none`
//! attention: <item> · <where> · waited <age>
//!                                      longest waiting first; or `attention: nothing`
//! eta: <ETA text | none>
//! next: <writer>: <NEXT>               one per orchestrator; or `next: none`
//! main: <main's live line>             only while it has one
//! liveness: <main live | main down for <age> | unknown: no T3 facts | n/a>
//! main thread: <thread | none> · <harness> · <provider model> · <state>
//! orch: <agent>                        one per Orch main launched
//! pr: <url> · <state>[ · PR check failed: <reason>]   only once `pr-open`
//! sub-sessions: Sub-sessions <n> of <cap>
//! ticket: <label> · <title> · <state text>[ · <agent>…][ · room <status>]
//!         [ · stopped by ask <n>…][ · drill <row>][ · Reviewer drill <row>][ · broken: <error>]
//! broken: <error>                      one per broken Record line no node holds
//! ```
//!
//! An agent is `<kind> <name> (<provider> <model>, thread <id>, <liveness>)`
//! with what the model knows. A drill row is `<DIAGNOSIS> <age>[ · rung
//! <n>]: [<queued word> · ]<reason>[ · asks main: <action>]`. An age is the
//! model's `age_text` at `now`. With no T3 facts the model has no liveness,
//! so the line says `unknown`: a daemon that is down never reads as a main
//! that is down (VRB-6).
//!
//! Ported from matt-board's `server/src/compiler/snapshot.ts` (its JSON for
//! the Claupit block became text: the block reads the Board's own API now).

use agent_flow_schema::model::{
    ActWhere, AskStatus, AskView, AttachedAgent, AttentionItem, AttentionSubject, Banner,
    DrillRowView, EffortModel, MdBlock, MdInline, MdRoot, Millis, ModelNode, TicketNode, age_text,
    main_line_text, sub_sessions_text,
};
use agent_flow_schema::vocab::EpochMs;
use agent_flow_schema::words::{
    self, JOIN, alarm_rule_word, ask_kind_word, effort_phase_word, harness_word,
    main_down_reason_word, provider_word, push_not_sent_text, role_word,
};

/// The snapshot of `model` at `now`, as `show` prints it. Pure.
pub fn snapshot_text(model: &EffortModel, now: EpochMs) -> String {
    let mut out: Vec<String> = Vec::new();
    let age = |since: EpochMs| age_since(since, now);

    let mut head = vec![model.effort.to_string()];
    head.extend(model.name.clone().filter(|name| !name.is_empty()));
    out.push(format!("effort: {}", head.join(JOIN)));
    out.push(format!(
        "environment: {}",
        model
            .environment
            .as_ref()
            .map_or_else(|| "none".to_owned(), ToString::to_string)
    ));
    let mut phase = vec![effort_phase_word(model.phase).to_owned()];
    if model.flags.legacy {
        phase.push(words::LEGACY_CHIP.to_owned());
    }
    if model.flags.abandoned.is_some() {
        phase.push(words::ABANDONED.to_owned());
    }
    if model.flags.settled.is_some() {
        phase.push(words::SETTLED.to_owned());
    }
    out.push(format!("phase: {}", phase.join(JOIN)));

    list(
        &mut out,
        "banner",
        "banners: none",
        model.banners.iter().map(|b| banner_text(b, now)),
    );
    list(
        &mut out,
        "ask",
        "asks: none",
        model.asks.iter().map(ask_text),
    );
    list(
        &mut out,
        "attention",
        "attention: nothing",
        model.attention.iter().map(|item| {
            let place = match item.act_where {
                ActWhere::Board => "on the Board",
                ActWhere::T3 => "in T3",
            };
            format!(
                "{}{JOIN}{place}{JOIN}waited {}",
                attention_text(item),
                age(item.since)
            )
        }),
    );
    out.push(format!(
        "eta: {}",
        model.eta.as_ref().map_or("none", |e| e.text.as_str())
    ));
    list(
        &mut out,
        "next",
        "next: none",
        model
            .next
            .iter()
            .flatten()
            .map(|n| format!("{}: {}", n.writer, n.line)),
    );
    if let Some(line) = &model.main_line {
        out.push(main_line_text(line, now));
    }
    out.push(format!("liveness: {}", liveness_text(model, now)));

    if let Some(main) = model.main() {
        let mut parts = vec![main.address.as_ref().map_or_else(
            || "none".to_owned(),
            |a| format!("{}{JOIN}{}", a.thread_id, harness_word(a.harness)),
        )];
        parts.extend(
            main.agent
                .as_ref()
                .map(|a| format!("{} {}", provider_word(a.provider), a.model)),
        );
        parts.push(main.node.state_text.clone());
        out.push(format!("main thread: {}", parts.join(JOIN)));
        for orch in &main.agents {
            out.push(format!("orch: {}", agent_text(orch)));
        }
        if let Some(pr) = &main.pr {
            let mut line = vec![
                pr.url.to_string(),
                if pr.merged.is_some() {
                    words::STATE_MERGED
                } else {
                    words::STATE_OPEN
                }
                .to_owned(),
            ];
            line.extend(
                pr.check_failed
                    .as_ref()
                    .map(|r| words::pr_check_failed_text(r.as_str())),
            );
            out.push(format!("pr: {}", line.join(JOIN)));
        }
    }
    out.push(format!(
        "sub-sessions: {}",
        sub_sessions_text(&model.sub_sessions)
    ));
    for node in &model.nodes {
        if let ModelNode::Ticket(t) = node {
            out.push(format!("ticket: {}", ticket_text(t, now)));
        }
    }
    for broken in &model.broken {
        out.push(format!("broken: {}", broken.error));
    }
    out.join("\n")
}

/// One Banner as `show` names it, at `now`: its title (BAN-12), then what it
/// names, each part joined by ` · ` (BAN-11). Pure.
pub fn banner_text(banner: &Banner, now: EpochMs) -> String {
    let age = |since: EpochMs| age_since(since, now);
    let mut parts = vec![banner.title().to_owned()];
    match banner {
        Banner::MainDown {
            since,
            reason,
            push_not_sent,
            ..
        } => {
            parts.push(format!("for {}", age(*since)));
            parts.push(main_down_reason_word(*reason).to_owned());
            parts.extend(
                push_not_sent
                    .as_ref()
                    .map(|r| push_not_sent_text(r.as_str())),
            );
        }
        Banner::DrillLate {
            rule,
            since,
            reason,
            push_not_sent,
            ..
        } => {
            parts.push(alarm_rule_word(*rule).to_owned());
            parts.push(format!("for {}", age(*since)));
            parts.push(reason.to_string());
            parts.extend(
                push_not_sent
                    .as_ref()
                    .map(|r| push_not_sent_text(r.as_str())),
            );
        }
        Banner::HarnessUnverified {
            harness,
            running,
            verified,
        } => {
            parts.push(harness_word(*harness).to_owned());
            parts.push(format!("running {running}"));
            parts.push(format!(
                "verified on {}",
                verified
                    .as_ref()
                    .map_or_else(|| "never".to_owned(), ToString::to_string)
            ));
        }
        Banner::MissingCapabilities {
            harness,
            capabilities,
        } => {
            parts.push(harness_word(*harness).to_owned());
            parts.extend(
                capabilities
                    .iter()
                    .map(|c| format!("{}: {}", c.capability, c.lost)),
            );
        }
        Banner::Merged { at, url, .. } => {
            parts.push(url.to_string());
            parts.push(format!("{} ago", age(*at)));
        }
        Banner::History { at } => parts.push(format!("the effort at {}", utc_text(*at))),
    }
    parts.join(JOIN)
}

/// `<what>: <item>` per item, or the empty line when there is none.
fn list(out: &mut Vec<String>, what: &str, empty: &str, items: impl Iterator<Item = String>) {
    let before = out.len();
    out.extend(items.map(|item| format!("{what}: {item}")));
    if out.len() == before {
        out.push(empty.to_owned());
    }
}

/// A moment as `2025-12-12 09:00 UTC`.
fn utc_text(at: EpochMs) -> String {
    i64::try_from(at.0)
        .ok()
        .and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok())
        .map_or_else(
            || at.0.to_string(),
            |t| t.strftime("%Y-%m-%d %H:%M UTC").to_string(),
        )
}

/// The model's `age_text` for the time from `since` to `now`.
fn age_since(since: EpochMs, now: EpochMs) -> String {
    age_text(Millis(now.0.saturating_sub(since.0)))
}

/// Main live, down since when, unknown with no T3 facts, or n/a on a
/// Finished or Legacy effort.
fn liveness_text(model: &EffortModel, now: EpochMs) -> String {
    if model.flags.finished.is_some() || model.flags.legacy {
        return "n/a".to_owned();
    }
    match &model.liveness {
        None => "unknown: no T3 facts".to_owned(),
        Some(l) if l.main_live => "main live".to_owned(),
        Some(l) => match l.main_down_since {
            Some(since) => format!("main down for {}", age_since(since, now)),
            None => "main down".to_owned(),
        },
    }
}

/// One ask: its number, kind, what it stops, its status and its title.
fn ask_text(ask: &AskView) -> String {
    let stops = ask
        .ticket
        .as_ref()
        .map_or_else(|| "every dispatch".to_owned(), |t| t.label());
    let status = match &ask.status {
        AskStatus::Open if ask.left_open => words::LEFT_OPEN.to_owned(),
        AskStatus::Open => words::STATE_OPEN.to_owned(),
        AskStatus::Sent { .. } => "answered, not recorded yet".to_owned(),
        AskStatus::Closed { .. } => "closed".to_owned(),
    };
    let mut parts = vec![
        ask.ask.to_string(),
        ask_kind_word(ask.kind).to_owned(),
        stops,
        status,
    ];
    parts.extend(ask.card.as_ref().map(|c| c.title.to_string()));
    parts.join(JOIN)
}

/// An item that Requires attention, in the Board's words.
fn attention_text(item: &AttentionItem) -> String {
    match &item.subject {
        AttentionSubject::Room { room } => {
            let mut parts = vec![format!("Room {}", room.label)];
            parts.extend(room.name.as_ref().map(ToString::to_string));
            parts.push(room.title.to_string());
            parts.extend(room.next_card.as_ref().map(|c| plain(&c.title)));
            let open = room.open_cards.len();
            parts.push(format!(
                "{open} card{} open",
                if open == 1 { "" } else { "s" }
            ));
            if room.offline {
                parts.push("offline: your Send will queue".to_owned());
            }
            parts.join(JOIN)
        }
        AttentionSubject::Ask {
            ask,
            ask_kind,
            ticket,
            title,
        } => {
            let mut head = format!("Main asks: ask {ask}, {}", ask_kind_word(*ask_kind));
            if let Some(t) = ticket {
                head.push_str(&format!(" for {}", t.label()));
            }
            let mut parts = vec![head];
            parts.extend(title.as_ref().map(ToString::to_string));
            parts.join(JOIN)
        }
        AttentionSubject::Prompt { thread } => {
            let who = match (&thread.role, &thread.name) {
                (Some(role), Some(name)) => format!("{} {name}", role_word(*role)),
                _ => "main".to_owned(),
            };
            let mut parts = vec![who];
            parts.extend(thread.ticket.as_ref().map(|t| t.label()));
            parts.push(words::PERMISSION_PROMPT.to_owned());
            parts.join(JOIN)
        }
        AttentionSubject::Down { alarm, .. } => {
            let mut parts = vec![
                words::banner_title(agent_flow_schema::model::BannerKind::MainDown).to_owned(),
                alarm.reason.to_string(),
            ];
            parts.extend(
                alarm
                    .push_not_sent
                    .as_ref()
                    .map(|r| push_not_sent_text(r.as_str())),
            );
            parts.join(JOIN)
        }
        AttentionSubject::Late { alarm, .. } => {
            let mut parts = vec![
                words::banner_title(agent_flow_schema::model::BannerKind::DrillLate).to_owned(),
            ];
            parts.extend(alarm.rule.map(|r| alarm_rule_word(r).to_owned()));
            parts.push(alarm.reason.to_string());
            parts.extend(
                alarm
                    .push_not_sent
                    .as_ref()
                    .map(|r| push_not_sent_text(r.as_str())),
            );
            parts.push(words::DRILL_LATE_ACTION.to_owned());
            parts.join(JOIN)
        }
    }
}

/// An agent: `<kind> <name> (<provider> <model>, thread <id>, <liveness>)`.
fn agent_text(agent: &AttachedAgent) -> String {
    let mut about = Vec::new();
    about.extend(
        agent
            .agent
            .as_ref()
            .map(|a| format!("{} {}", provider_word(a.provider), a.model)),
    );
    about.extend(agent.thread.as_ref().map(|t| format!("thread {t}")));
    about.extend(agent.liveness.map(|l| words::liveness_word(l).to_owned()));
    let name = format!("{} {}", role_word(agent.role), agent.name);
    if about.is_empty() {
        name
    } else {
        format!("{name} ({})", about.join(", "))
    }
}

/// A drill row: `<DIAGNOSIS>[ <age>][ · rung <n>]: [<queued word> · ]<reason>[ ·
/// asks main: <action>]`. The age drops out when the row has no `since`.
fn drill_text(row: &DrillRowView, now: EpochMs) -> String {
    let mut head = vec![match row.since {
        Some(since) => format!("{} {}", row.diagnosis, age_since(since, now)),
        None => row.diagnosis.to_string(),
    }];
    head.extend(row.rung.map(|r| format!("rung {}", r.get())));
    let mut why: Vec<String> = row
        .queued
        .map(|q| words::queued_reason_word(q).to_owned())
        .into_iter()
        .collect();
    why.push(row.reason.to_string());
    let mut parts = vec![format!("{}: {}", head.join(JOIN), why.join(JOIN))];
    parts.extend(row.action.as_ref().map(|a| format!("asks main: {a}")));
    parts.join(JOIN)
}

/// One ticket, as the graph and its detail show it.
fn ticket_text(t: &TicketNode, now: EpochMs) -> String {
    let mut parts = vec![
        t.label.clone(),
        t.title.to_string(),
        t.node.state_text.clone(),
    ];
    parts.extend(t.agents.iter().map(agent_text));
    if let Some(status) = t.room.as_ref().and_then(|r| r.status) {
        parts.push(format!("room {status}"));
    }
    if !t.asks.is_empty() {
        let asks: Vec<String> = t.asks.iter().map(ToString::to_string).collect();
        parts.push(format!("stopped by ask {}", asks.join(", ")));
    }
    parts.extend(
        t.drill
            .as_ref()
            .map(|r| format!("drill {}", drill_text(r, now))),
    );
    parts.extend(
        t.reviewer_drill
            .as_ref()
            .map(|r| format!("Reviewer drill {}", drill_text(r, now))),
    );
    parts.extend(
        t.node
            .broken
            .as_ref()
            .map(|b| format!("broken: {}", b.error)),
    );
    parts.join(JOIN)
}

/// A Markdown tree as one line of plain text.
fn plain(root: &MdRoot) -> String {
    let mut out = String::new();
    for block in &root.children {
        if !out.is_empty() {
            out.push(' ');
        }
        block_text(block, &mut out);
    }
    out
}

fn block_text(block: &MdBlock, out: &mut String) {
    match block {
        MdBlock::Paragraph { children } | MdBlock::Heading { children, .. } => {
            inline_text(children, out);
        }
        MdBlock::Code { value, .. } => out.push_str(value),
        MdBlock::List { children, .. } => {
            for item in children {
                for block in &item.children {
                    block_text(block, out);
                }
            }
        }
        MdBlock::Blockquote { children } => {
            for block in children {
                block_text(block, out);
            }
        }
        _ => {}
    }
}

fn inline_text(inlines: &[MdInline], out: &mut String) {
    for inline in inlines {
        match inline {
            MdInline::Text { value } | MdInline::InlineCode { value } => out.push_str(value),
            MdInline::Break => out.push(' '),
            MdInline::Emphasis { children }
            | MdInline::Strong { children }
            | MdInline::Link { children, .. } => inline_text(children, out),
            MdInline::Image { alt, .. } => out.push_str(alt),
        }
    }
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
        Abandoned, AlarmRule, Liveness, MainDownReason, MissingCapability, Settled, WebLink,
    };
    use agent_flow_schema::vocab::{Harness, HttpsUrl, Line};
    use serde_json::json;

    use super::*;
    use crate::compile::{Moment, compile};
    use crate::eta::tests::{Fx, MIN, T0};

    fn line(text: &str) -> Line {
        Line::try_from(text).unwrap()
    }

    #[test]
    fn every_banner_kind_has_its_words() {
        // from server/src/compiler/snapshot.ts (bannerText), one row per kind (BAN-7).
        let now = EpochMs(T0 + 12 * MIN);
        let t3 = Some(WebLink::try_from("https://t3.example/t/1").unwrap());
        let table = [
            (
                Banner::MainDown {
                    since: EpochMs(T0),
                    reason: MainDownReason::Archived,
                    t3: t3.clone(),
                    push_not_sent: None,
                    abandon_offered: true,
                },
                "Main down · for 12m · main's thread is archived",
            ),
            (
                Banner::MainDown {
                    since: EpochMs(T0),
                    reason: MainDownReason::T3Silent,
                    t3: None,
                    push_not_sent: Some(line("pushes are off")),
                    abandon_offered: true,
                },
                "Main down · for 12m · T3 does not answer · push not sent: pushes are off",
            ),
            (
                Banner::DrillLate {
                    rule: AlarmRule::Ticket,
                    since: EpochMs(T0 + 9 * MIN),
                    reason: line("Room 04 STALLED 25m"),
                    t3,
                    push_not_sent: Some(line("the endpoint refused it")),
                },
                "Drill late · the ticket rule · for 3m · Room 04 STALLED 25m · push not sent: the endpoint refused it",
            ),
            (
                Banner::HarnessUnverified {
                    harness: Harness::ClaudeT3,
                    running: line("Claude Code 2.3.1"),
                    verified: Some(line("2.2.0")),
                },
                "Harness unverified · Claude in T3 · running Claude Code 2.3.1 · verified on 2.2.0",
            ),
            (
                Banner::HarnessUnverified {
                    harness: Harness::CodexT3,
                    running: line("codex 0.9"),
                    verified: None,
                },
                "Harness unverified · Codex in T3 · running codex 0.9 · verified on never",
            ),
            (
                Banner::MissingCapabilities {
                    harness: Harness::CodexT3,
                    capabilities: vec![
                        MissingCapability {
                            id: "CAP-1".try_into().unwrap(),
                            capability: line("child tasks"),
                            lost: line("no lanes on Codex"),
                        },
                        MissingCapability {
                            id: "CAP-2".try_into().unwrap(),
                            capability: line("image generation"),
                            lost: line("no brand images"),
                        },
                    ],
                },
                "Missing capabilities · Codex in T3 · child tasks: no lanes on Codex · image generation: no brand images",
            ),
            (
                Banner::Merged {
                    at: EpochMs(T0 + 2 * MIN),
                    url: HttpsUrl::try_from("https://github.com/b/fx/pull/9").unwrap(),
                    settle_offered: true,
                },
                "Merged · https://github.com/b/fx/pull/9 · 10m ago",
            ),
            (
                Banner::History { at: EpochMs(T0) },
                "History · the effort at 2025-12-12 09:00 UTC",
            ),
        ];
        for (banner, text) in table {
            assert_eq!(banner_text(&banner, now), text, "{banner:?}");
        }
    }

    #[test]
    fn every_line_part_has_its_words() {
        // from server/src/compiler/snapshot.ts (agentText, drillText,
        // attentionText): the parts the glance effort does not reach.
        fn read<T: serde::de::DeserializeOwned>(v: serde_json::Value) -> T {
            serde_json::from_value(v).unwrap()
        }
        let now = EpochMs(T0 + 12 * MIN);
        let lane: AttachedAgent = read(json!({
            "name": "orch-a", "role": "orch", "subSession": true, "since": T0,
            "writer": "orch:orch-a", "thread": "t-l7", "agentId": null,
            "agent": { "provider": "openai", "model": "gpt-6.2-sol" },
            "harness": "codex-t3", "branch": null, "base": null, "worktree": null,
            "t3": null, "liveness": "in-turn"
        }));
        assert_eq!(
            agent_text(&lane),
            "Orch orch-a (OpenAI gpt-6.2-sol, thread t-l7, in a turn)"
        );
        let bare = AttachedAgent {
            agent: None,
            thread: None,
            liveness: None,
            ..lane
        };
        assert_eq!(agent_text(&bare), "Orch orch-a");

        let row = |extra: serde_json::Value| -> DrillRowView {
            let mut v = json!({
                "subject": "build:07", "diagnosis": "QUEUED", "kind": "ticket",
                "since": T0 + 9 * MIN, "askingSince": null, "rung": null,
                "reason": "owned files overlap Lane-06", "queued": "overlap",
                "stalled": null, "action": null, "strays": [], "recordedAt": null
            });
            for (k, x) in extra.as_object().unwrap() {
                v[k] = x.clone();
            }
            read(v)
        };
        let drills = [
            (
                row(json!({})),
                "QUEUED 3m: waiting for an overlapping lane · owned files overlap Lane-06",
            ),
            (
                row(json!({
                    "diagnosis": "STALLED", "queued": null, "rung": 2,
                    "reason": "API error 529", "action": "nudge Lane-07"
                })),
                "STALLED 3m · rung 2: API error 529 · asks main: nudge Lane-07",
            ),
            (
                row(json!({ "since": null, "queued": null, "diagnosis": "OK", "reason": "fine" })),
                "OK: fine",
            ),
        ];
        for (r, text) in drills {
            assert_eq!(drill_text(&r, now), text);
        }

        let item = |subject: serde_json::Value| -> AttentionItem {
            read(json!({
                "id": "x", "effort": "fx-show-2025-12-12", "effortTitle": "fx",
                "since": T0, "where": "t3", "subject": subject
            }))
        };
        let alarm = |kind: &str, rule: Option<&str>| {
            json!({
                "kind": kind, "rule": rule, "since": T0,
                "reason": "T3 does not answer", "pushNotSent": "pushes are off"
            })
        };
        let items = [
            (
                item(json!({ "kind": "prompt", "thread": {
                    "role": "lane", "name": "Lane-07", "ticket": "build:07",
                    "thread": "t-l7", "t3": null
                } })),
                format!("lane Lane-07 · B7 · {}", words::PERMISSION_PROMPT),
            ),
            (
                item(json!({ "kind": "prompt", "thread": {
                    "role": null, "name": null, "ticket": null, "thread": "t-main", "t3": null
                } })),
                format!("main · {}", words::PERMISSION_PROMPT),
            ),
            (
                item(json!({ "kind": "down", "alarm": alarm("main-down", None), "t3": null })),
                "Main down · T3 does not answer · push not sent: pushes are off".to_owned(),
            ),
            (
                item(
                    json!({ "kind": "late", "alarm": alarm("drill-late", Some("ticket")), "t3": null }),
                ),
                format!(
                    "Drill late · the ticket rule · T3 does not answer · push not sent: pushes are off · {}",
                    words::DRILL_LATE_ACTION
                ),
            ),
        ];
        for (i, text) in items {
            assert_eq!(attention_text(&i), text);
        }
    }

    /// Effort `fx-show-2025-12-12`: decisions 04 and 05, room 04 waiting on
    /// one Card, a hard stop on 05, main's NEXT.
    fn shown() -> Fx {
        Fx::new("fx-show-2025-12-12", T0)
            .decision(T0 + MIN, 4)
            .decision(T0 + MIN, 5)
            .line(json!(["room:04", T0 + 2 * MIN, {
                "verb": "create", "address": { "harness": "claude-t3", "threadId": "t-r4" },
                "agent": { "provider": "anthropic", "model": "claude-opus-5-5" },
                "ticket": "decision:04", "name": "Room-04", "kind": "grilling", "type": "technical",
                "resolvedPath": "/home/b/fx/.scratch/e/RESOLVED-04.md"
            }]))
            .line(json!(["room:04", T0 + 3 * MIN, {
                "verb": "patch", "address": { "harness": "claude-t3", "threadId": "t-r4" },
                "patch": { "status": "waiting", "cards": [
                    { "id": "1.1", "round": 1, "title": "Which **one**?" }
                ] }
            }]))
            .line(json!(["main", T0 + 4 * MIN, {
                "verb": "ask-open", "kind": "hard-stop", "ticket": "decision:05",
                "card": { "title": "Ship it?", "body": "Pick one.", "options": [
                    { "letter": "A", "text": "Yes" }, { "letter": "B", "text": "No" }
                ] }
            }]))
            .line(json!(["main", T0 + 5 * MIN, { "verb": "next", "line": "read this first" }]))
    }

    #[test]
    fn the_snapshot_prints_the_live_models_words() {
        // from test/seam1/34-show.test.ts ("prints the live model's words:
        // attention, ETA, NEXT, state words")
        let now = EpochMs(T0 + 10 * MIN);
        let sources = shown().sources();
        let mut model = compile(&sources, None, Moment::Live { now }).unwrap();
        model.eta = crate::eta::eta(&model, &sources, &[], now, &jiff::tz::TimeZone::UTC);
        let text = snapshot_text(&model, now);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines,
            [
                "effort: fx-show-2025-12-12 · fx",
                "environment: box",
                "phase: decisions",
                "banners: none",
                "ask: 1 · hard stop · 05 · open · Ship it?",
                "attention: Room 04 · Room-04 · Ticket 04 · Which one? · 1 card open · on the Board · waited 7m",
                "attention: Main asks: ask 1, hard stop for 05 · Ship it? · on the Board · waited 6m",
                "eta: not enough history yet · waiting on you now: 1 room and 1 hard stop · build: no tickets yet",
                "next: main: read this first",
                "main: turn state unknown · nothing waiting · Sub-sessions 0 of 10",
                "liveness: unknown: no T3 facts",
                "main thread: t-main · Claude in T3 · running",
                "sub-sessions: Sub-sessions 0 of 10",
                "ticket: 04 · Ticket 04 · needs you · room waiting",
                "ticket: 05 · Ticket 05 · needs you · stopped by ask 1",
            ],
            "{text}"
        );
    }

    /// The phase line names how the effort was put away: Legacy, abandoned
    /// or settled (ticket 20, user story 50; ADR 0044).
    #[test]
    fn the_phase_line_names_a_put_away_effort() {
        let now = EpochMs(T0 + 10 * MIN);
        let sources = shown().sources();
        let model = compile(&sources, None, Moment::Live { now }).unwrap();
        let abandoned = Abandoned {
            at: Some(EpochMs(T0 + 6 * MIN)),
            main_down_since: Some(EpochMs(T0 + 5 * MIN)),
        };
        // (legacy, abandoned, settled) → the phase line
        let table = [
            ((false, false, false), "phase: decisions"),
            ((false, false, true), "phase: decisions · settled"),
            ((false, true, false), "phase: decisions · abandoned"),
            (
                (true, true, false),
                "phase: decisions · matt-board · abandoned",
            ),
            (
                (false, true, true),
                "phase: decisions · abandoned · settled",
            ),
        ];
        for ((legacy, abandon, settled), expected) in table {
            let mut model = model.clone();
            model.flags.legacy = legacy;
            model.flags.abandoned = abandon.then(|| abandoned.clone());
            model.flags.settled = settled.then_some(Settled {
                at: EpochMs(T0 + 7 * MIN),
            });
            let text = snapshot_text(&model, now);
            let phase: Vec<&str> = text.lines().filter(|l| l.starts_with("phase: ")).collect();
            assert_eq!(phase, [expected], "{text}");
        }
    }

    #[test]
    fn liveness_reads_unknown_live_down_or_na() {
        // from test/seam1/34-show.test.ts ("with main stopped it reads down; with
        // no Board answering, unknown"; "a Finished effort's main reads n/a")
        let now = EpochMs(T0 + 10 * MIN);
        let sources = shown().sources();
        let mut model = compile(&sources, None, Moment::Live { now }).unwrap();
        let live = |main_live, since: Option<u64>| Liveness {
            t3_answers: true,
            linked: main_live,
            main_live,
            main_down_since: since.map(EpochMs),
            harness: None,
        };
        let table = [
            (None, "liveness: unknown: no T3 facts"),
            (Some(live(true, None)), "liveness: main live"),
            (
                Some(live(false, Some(T0 + 4 * MIN))),
                "liveness: main down for 6m",
            ),
        ];
        for (liveness, expected) in table {
            model.liveness = liveness;
            let text = snapshot_text(&model, now);
            assert!(text.lines().any(|l| l == expected), "{expected}: {text}");
        }
        let mut finished = shown()
            .line(json!(["main", T0 + 7 * MIN, {
                "verb": "pr-open", "url": "https://github.com/b/fx/pull/9"
            }]))
            .merged(T0 + 8 * MIN)
            .sources();
        finished.main.journal.push(crate::compile::Entry::Broken {
            line: 9,
            error: "not JSON".to_owned(),
            at: None,
            raw: None,
        });
        let model = compile(&finished, None, Moment::Live { now }).unwrap();
        let text = snapshot_text(&model, now);
        assert!(text.lines().any(|l| l == "liveness: n/a"), "{text}");
        assert!(text.lines().any(|l| l == "phase: finished"), "{text}");
        assert!(
            text.lines()
                .any(|l| l == "banner: Merged · https://github.com/b/fx/pull/9 · 2m ago"),
            "{text}"
        );
        assert!(text.lines().any(|l| l == "attention: nothing"), "{text}");
        assert!(
            text.lines()
                .any(|l| l == "pr: https://github.com/b/fx/pull/9 · merged"),
            "{text}"
        );
        assert!(
            text.lines()
                .any(|l| l.starts_with("broken: ") && l.contains("not JSON")),
            "{text}"
        );
    }
}
