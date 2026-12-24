//! The words more than one view prints, or that the daemon prints too,
//! written once (CHIP-10, BAN-12). The `export_bindings` test writes every
//! map and word here into `web/src/generated/words.ts`, so no view, verb or
//! compiler module keeps its own copy.
//!
//! A map over a vocabulary is one function with one arm per value and no
//! `_` arm, so a new value fails the build until it has its word; its
//! [`WordMap`] entry exports it, keyed by the value as the API writes it.

use crate::model::{
    AlarmRule, BannerKind, EffortPhase, MainDownReason, NodePhase, OutstandingSend, QueuedReason,
    ReadOnlyReason, StalledCause, ThreadLiveness,
};
use crate::routes::TsType;
use crate::vocab::{AgentRole, AskKind, Harness, Provider, RoomKind, RoomType, TicketType};

// ---------------------------------------------------------------------------
// Word maps

/// Each Banner's title (BAN-12): the page's `aria-label` and title span,
/// and `banner_text` in `agent-flow show`.
pub const fn banner_title(kind: BannerKind) -> &'static str {
    match kind {
        BannerKind::MainDown => "Main down",
        BannerKind::DrillLate => "Drill late",
        BannerKind::HarnessUnverified => "Harness unverified",
        BannerKind::MissingCapabilities => "Missing capabilities",
        BannerKind::Merged => "Merged",
        BannerKind::History => "History",
    }
}

/// A node's phase in words (ADR 0007's legend).
pub const fn phase_word(phase: NodePhase) -> &'static str {
    match phase {
        NodePhase::Waiting => "waiting",
        NodePhase::Working => "working",
        NodePhase::ReadyToStart => "ready to start",
        NodePhase::Next => "next",
        NodePhase::Done => "done",
    }
}

/// An effort's phase in words, as its card and `show` print it.
pub const fn effort_phase_word(phase: EffortPhase) -> &'static str {
    match phase {
        EffortPhase::Research => "research",
        EffortPhase::Decisions => "decisions",
        EffortPhase::Spec => "spec",
        EffortPhase::Build => "build",
        EffortPhase::Ship => "ship",
        EffortPhase::Finished => "finished",
    }
}

/// Which rule raised a Drill late alarm, in words: the Banner, its row and `show`.
pub const fn alarm_rule_word(rule: AlarmRule) -> &'static str {
    match rule {
        AlarmRule::Ticket => "the ticket rule",
        AlarmRule::Ring => "no turn after a ring",
    }
}

/// Why main is down, in words: the Main down Banner and `show`.
pub const fn main_down_reason_word(reason: MainDownReason) -> &'static str {
    match reason {
        MainDownReason::T3Silent => "T3 does not answer",
        MainDownReason::Archived => "main's thread is archived",
        MainDownReason::Missing => "main's thread is missing",
        MainDownReason::Failed => "main's thread failed",
    }
}

/// An ask's kind in words: "Main asks you", home's cards, `show` and pushes.
pub const fn ask_kind_word(kind: AskKind) -> &'static str {
    match kind {
        AskKind::Fyi => "FYI",
        AskKind::HardStop => "hard stop",
        AskKind::Consent => "Consent ask",
        AskKind::Secret => "Secret Card",
        AskKind::Pr => "PR",
    }
}

/// A harness in words (ADR 0028): the node detail and `whoami`.
pub const fn harness_word(harness: Harness) -> &'static str {
    match harness {
        Harness::ClaudeT3 => "Claude in T3",
        Harness::CodexT3 => "Codex in T3",
    }
}

/// A provider in words: its mark's label on every agent.
pub const fn provider_word(provider: Provider) -> &'static str {
    match provider {
        Provider::Anthropic => "Anthropic",
        Provider::Openai => "OpenAI",
    }
}

/// An agent's kind in words: the node detail, `whoami` and `show`.
pub const fn role_word(role: AgentRole) -> &'static str {
    match role {
        AgentRole::Room => "room",
        AgentRole::Helper => "helper",
        AgentRole::Orch => "Orch",
        AgentRole::Lane => "lane",
        AgentRole::Reviewer => "Reviewer",
    }
}

/// What a room decides, in words (ADR 0013): its chip and `show`.
pub const fn room_type_word(room_type: RoomType) -> &'static str {
    match room_type {
        RoomType::Domain => "Domain",
        RoomType::Technical => "Technical",
        RoomType::Experience => "Experience",
    }
}

/// A ticket's Ticket type in words (ADR 0049): the Type badge's
/// accessible name and tooltip, and the node detail's tag.
pub const fn ticket_type_word(ticket_type: TicketType) -> &'static str {
    match ticket_type {
        TicketType::Research => "Research",
        TicketType::Build => "Build",
        TicketType::Domain => "Domain",
        TicketType::Technical => "Technical",
        TicketType::Experience => "Experience",
    }
}

/// What a room runs, in words (ADR 0049): the node detail's kind chip.
pub const fn room_kind_word(kind: RoomKind) -> &'static str {
    match kind {
        RoomKind::Grilling => "Grilling",
        RoomKind::Prototype => "Prototype",
    }
}

/// A thread's liveness in words: agent marks, the room header and `show`.
pub const fn liveness_word(liveness: ThreadLiveness) -> &'static str {
    match liveness {
        ThreadLiveness::InTurn => "in a turn",
        ThreadLiveness::Idle => "idle",
        ThreadLiveness::Prompt => "waiting on you in T3",
        ThreadLiveness::Background => "idle, working in the background",
        ThreadLiveness::Stalled => "stalled",
        ThreadLiveness::Unknown => "unknown",
        ThreadLiveness::Offline => "offline",
    }
}

/// Why a ticket is `QUEUED`, in words: its chip, its detail and the drill's
/// reason (spec "The drill's rows").
pub const fn queued_reason_word(reason: QueuedReason) -> &'static str {
    match reason {
        QueuedReason::Overlap => "waiting for an overlapping lane",
        QueuedReason::Cap => "waiting for a free Sub-session",
        QueuedReason::OpenaiSlot => "waiting for the OpenAI lane slot",
        QueuedReason::Ask => "stopped by an ask",
    }
}

/// Why a row is `STALLED`, in words: its chip and the drill's reason.
pub const fn stalled_cause_word(cause: StalledCause) -> &'static str {
    match cause {
        StalledCause::ApiError => "API error",
        StalledCause::StepEnded => "a step ended with the thread idle",
        StalledCause::Silent => "nothing running and nothing said",
    }
}

/// Why a room's Cards are read-only, in words: the room header and `show`.
pub const fn read_only_word(reason: ReadOnlyReason) -> &'static str {
    match reason {
        ReadOnlyReason::Resolved => "resolved",
        ReadOnlyReason::Dropped => "dropped",
        ReadOnlyReason::Finished => "the effort is finished",
        ReadOnlyReason::Legacy => "a matt-board effort",
    }
}

// ---------------------------------------------------------------------------
// Words

/// What a view adds while a ticket waits on Bernardo (CHIP-12).
pub const NEEDS_YOU: &str = "needs you";
/// What joins the parts of a composed line: `claimed · needs you`, a
/// Banner's title and its text (BAN-11), main's live line.
pub const JOIN: &str = " · ";

/// Main's state word once its PR merged; the PR's too.
pub const STATE_MERGED: &str = "merged";
/// Main's state word while it is down.
pub const STATE_DOWN: &str = "down";
/// Main's state word while an ask that names no ticket stops it.
pub const STATE_STOPPED_ON_ASK: &str = "stopped on an ask";
/// Main's state word once its work is done.
pub const STATE_DONE: &str = "done";
/// Main's state word otherwise.
pub const STATE_RUNNING: &str = "running";
/// The spec's state word while it is written.
pub const STATE_BEING_WRITTEN: &str = "being written";
/// The PR's state word before `pr-open`.
pub const STATE_NOT_OPEN_YET: &str = "not open yet";
/// The PR's state word while open.
pub const STATE_OPEN: &str = "open";

/// What joins a label to its text: `main: …`, `push not sent: <reason>`,
/// `PR check failed: <reason>`.
pub const LABEL_JOIN: &str = ": ";
/// What joins a number to its word and one word to the next in a composed
/// line (`2 tickets waiting`, `3h 20m`, `Sub-sessions 4 of 10`).
pub const SPACE: &str = " ";
/// An age's minutes: `6m`.
pub const AGE_MINUTES: &str = "m";
/// An age's hours: `3h 20m`.
pub const AGE_HOURS: &str = "h";
/// An age's days: `2d 4h`.
pub const AGE_DAYS: &str = "d";

/// A broken node's mark, in place of its state word (ADR 0007).
pub const BROKEN: &str = "⚠ broken";

/// Main's live line opens with it and [`LABEL_JOIN`]: `main: <turn> · …`. Its turn reads
/// [`liveness_word`]'s in a turn or idle, with the age.
pub const MAIN_LINE: &str = "main";
/// Main's live line: the reach cannot say.
pub const TURN_UNKNOWN: &str = "turn state unknown";
/// Main's live line: no ticket waits on main.
pub const NOTHING_WAITING: &str = "nothing waiting";
/// Main's live line: `1 ticket waiting, oldest 12m`.
pub const TICKET_WAITING: &str = "ticket waiting, oldest";
/// Main's live line: `2 tickets waiting, oldest 12m`.
pub const TICKETS_WAITING: &str = "tickets waiting, oldest";
/// Main's live line: `Sub-sessions N of 10`.
pub const SUB_SESSIONS: &str = "Sub-sessions";
/// Between a count and its cap: `Sub-sessions 4 of 10`.
pub const OF: &str = "of";

/// An alarm's Banner and row while its push was not sent:
/// `push not sent: <reason>` (PSH-6).
pub const PUSH_NOT_SENT: &str = "push not sent";
/// A device's Sidebar line once its Web Push subscription expired (PSH-6).
pub const PUSHES_OFF_EXPIRED: &str = "pushes off: subscription expired";
/// The PR node while the last PR check failed: `PR check failed: <reason>`.
pub const PR_CHECK_FAILED: &str = "PR check failed";
/// A Legacy effort's chip (ADR 0032).
pub const LEGACY_CHIP: &str = "matt-board";
/// The Settled shelf's name, at the foot of home and of the Sidebar (ADR 0044).
pub const SETTLED_SHELF: &str = "Settled";
/// A Settled effort's word: `show`'s phase line.
pub const SETTLED: &str = "settled";
/// An Abandoned effort's word: its chip on the Settled shelf and `show`'s
/// phase line.
pub const ABANDONED: &str = "abandoned";
/// An answer typed in a conversation rather than sent from the Board.
pub const VIA_CONVERSATION: &str = "via conversation";
/// On a verdict whose Reviewer's other provider was not used (ADR 0036).
pub const OTHER_PROVIDER_UNAVAILABLE: &str = "other provider unavailable";
/// The drill's reason on a thread waiting on a permission prompt.
pub const PERMISSION_PROMPT: &str = "a permission prompt waits in T3";
/// An open ask on a Finished effort.
pub const LEFT_OPEN: &str = "left open when the effort finished";
/// What Bernardo does about a Drill late alarm (ADR 0020, 0030).
pub const DRILL_LATE_ACTION: &str = "open main's thread in T3: tell it to drill if it is idle, interrupt it if it is stuck in a turn";
/// The summary at the end of a device's quiet hours: `N things wait for you`.
pub const QUIET_SUMMARY: &str = "things wait for you";
/// The same for one: `1 thing waits for you`.
pub const QUIET_SUMMARY_ONE: &str = "thing waits for you";
/// A Consent ask's allowing button (ADR 0028).
pub const HOLD_TO_ALLOW: &str = "Hold to allow";
/// What an ETA cell says while there is no ETA yet (home's card, the Status band).
pub const NO_ETA_YET: &str = "No ETA yet";

// ---------------------------------------------------------------------------
// The Sidebar's word-less states (ADR 0050; CHIP-17)

/// An effort's State badge on its Project mark's corner (ADR 0050): the
/// page draws it from the served rolled-up phase and from knowing the
/// Environment is offline, so it is no model field. Waiting and every other
/// state draw none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::VariantArray)]
pub enum StateBadge {
    /// It works: a blue dot, pulsing.
    Working,
    /// Its PR merged: a teal check.
    Merged,
    /// Its main Status Record is broken: a coral dot.
    Broken,
    /// Its Environment is offline: a hollow ring, over any other.
    Offline,
}

/// A State badge's state in words: the badge has none of its own, so the
/// row's accessible name and tooltip say it.
pub const fn state_badge_word(badge: StateBadge) -> &'static str {
    match badge {
        StateBadge::Working => phase_word(NodePhase::Working),
        StateBadge::Merged => STATE_MERGED,
        StateBadge::Broken => "broken",
        StateBadge::Offline => "offline",
    }
}

/// An effort row's Count, after its number: `2 waiting on you` (CHIP-17).
pub const WAITING_ON_YOU: &str = "waiting on you";

// ---------------------------------------------------------------------------
// A Sent Card and an outstanding Send (ADR 0046; CHIP-17)

/// The state word of a node whose room has a Send queued (logged, not yet
/// delivered), and the room header's and Sidebar's.
pub const SEND_QUEUED: &str = "Send queued";
/// The state word of a node whose room has a Delivered Send it has not
/// handled.
pub const WITH_THE_ROOM: &str = "with the room";
/// A Sent Card's chip.
pub const CARD_SENT: &str = "sent";
/// A Sent Card's option.
pub const YOUR_ANSWER_SENT: &str = "your answer · sent";
/// His option once the room took it in.
pub const YOUR_ANSWER: &str = "your answer";
/// His option on a Card the room asked back on, before ` #3`.
pub const YOU_SENT_THIS_IN: &str = "you sent this in";
/// A Send's name, before its number: `Send #3`.
pub const SEND_NUMBER: &str = "Send #";
/// A Sent Card's foot while its Send is queued: `Send #3 · queued`.
pub const SEND_FOOT_QUEUED: &str = "queued";
/// A Sent Card's foot once delivered, before its time: `Send #3 · with
/// the room since 14:02`.
pub const SEND_FOOT_WITH_THE_ROOM: &str = "with the room since";
/// A taken-in Card's foot opens with it: `Answered in Send #3 · taken in
/// 14:03`.
pub const ANSWERED_IN: &str = "Answered in";
/// A taken-in Card's foot, before its time.
pub const TAKEN_IN: &str = "taken in";
/// An asked-back Card's foot, after its Send: `Send #3 handled · the room
/// asked back in the thread`.
pub const SEND_HANDLED: &str = "handled";
/// An asked-back Card's foot, after its Send's handled word.
pub const ASKED_BACK: &str = "the room asked back in the thread";
/// A followed-up Card's foot, before the follow-up Card: `continued in 3.1`.
pub const CONTINUED_IN: &str = "continued in";
/// The room header's chip while the room works on an outstanding Send:
/// `working on Send #3`.
pub const WORKING_ON: &str = "working on";
/// The thread toggle's count of the room's entries since an asked-back
/// Send: `Thread (1 new)`.
pub const THREAD_NEW: &str = "new";

/// A node's state word while its room has the Send outstanding:
/// `with the room` once delivered, else `Send queued`.
pub const fn outstanding_send_word(send: &OutstandingSend) -> &'static str {
    if send.delivered.is_some() {
        WITH_THE_ROOM
    } else {
        SEND_QUEUED
    }
}

// ---------------------------------------------------------------------------
// The head of a text the daemon dispatches (RCH-4; ADR 0009, 0030)

/// The maker every dispatched text's head names.
pub const DISPATCH_MAKER: &str = "created by agent-flow";
/// Who a Send and an ask's answer come from, in their head.
pub const FROM_BOARD: &str = "from Bernardo on the Board";
/// The separator between a dispatched head's parts.
pub const HEAD_SEPARATOR: &str = " · ";
/// A Send's head word, before its number: `SEND N`.
pub const SEND_WORD: &str = "SEND";
/// A Send's line for an accept on an ordinary Card: `4.1 · answer: accept
/// your recommendation`.
pub const ANSWER_ACCEPT: &str = "answer: accept your recommendation";
/// A Send's line for an accept on the Resolution card: `R · answer:
/// resolution accepted` (Bernardo, 2026-12-15).
pub const ANSWER_RESOLUTION_ACCEPTED: &str = "answer: resolution accepted";

/// A Send's head, `SEND N · from Bernardo on the Board · created by
/// agent-flow`: delivery dispatches it before the Send's body, and `room
/// pending` prints the same (ADR 0009: one formatter).
pub fn send_head(n: u32) -> String {
    [
        format!("{SEND_WORD} {n}").as_str(),
        FROM_BOARD,
        DISPATCH_MAKER,
    ]
    .join(HEAD_SEPARATOR)
}

/// `push not sent: <reason>`.
pub fn push_not_sent_text(reason: &str) -> String {
    format!("{PUSH_NOT_SENT}{LABEL_JOIN}{reason}")
}

/// `PR check failed: <reason>`.
pub fn pr_check_failed_text(reason: &str) -> String {
    format!("{PR_CHECK_FAILED}{LABEL_JOIN}{reason}")
}

/// `N things wait for you` (`1 thing waits for you`).
pub fn quiet_summary_text(count: u32) -> String {
    if count == 1 {
        format!("1{SPACE}{QUIET_SUMMARY_ONE}")
    } else {
        format!("{count}{SPACE}{QUIET_SUMMARY}")
    }
}

/// The versions a Harness runs or last passed its verification on (Harness
/// unverified): `T3 <t3 version>`, after the harness's own version when it
/// is known, `<harness version>, T3 <t3 version>`.
pub fn versions_text(harness_version: Option<&str>, t3_version: &str) -> String {
    match harness_version {
        Some(harness) => format!("{harness}, T3 {t3_version}"),
        None => format!("T3 {t3_version}"),
    }
}

// ---------------------------------------------------------------------------
// The export registry

/// One word map, as `words.ts` exports it:
/// `export const <NAME>: Readonly<Record<<Key>, string>>`.
pub struct WordMap {
    /// Its name in `words.ts`.
    pub name: &'static str,
    /// Its doc comment.
    pub doc: &'static str,
    /// The vocabulary it is keyed by.
    pub key: TsType,
    /// Each value as the API writes it, with its word, in declared order.
    pub entries: fn() -> Vec<(&'static str, &'static str)>,
}

/// One word, as `words.ts` exports it: `export const <NAME> = "<text>"`.
pub struct Word {
    /// Its name in `words.ts`.
    pub name: &'static str,
    /// Its doc comment.
    pub doc: &'static str,
    /// The word.
    pub text: &'static str,
}

/// Each value of a vocabulary with its word.
fn entries<T>(word: fn(T) -> &'static str) -> Vec<(&'static str, &'static str)>
where
    T: strum::VariantArray + Copy + Into<&'static str>,
{
    T::VARIANTS
        .iter()
        .map(|v| ((*v).into(), word(*v)))
        .collect()
}

/// Every word map `words.ts` exports.
pub fn word_maps() -> Vec<WordMap> {
    vec![
        WordMap {
            name: "BANNER_TITLES",
            doc: "Each Banner's title (BAN-12).",
            key: TsType::of::<BannerKind>(),
            entries: || entries(banner_title),
        },
        WordMap {
            name: "PHASE_WORDS",
            doc: "A node's phase in words.",
            key: TsType::of::<NodePhase>(),
            entries: || entries(phase_word),
        },
        WordMap {
            name: "EFFORT_PHASE_WORDS",
            doc: "An effort's phase in words.",
            key: TsType::of::<EffortPhase>(),
            entries: || entries(effort_phase_word),
        },
        WordMap {
            name: "ALARM_RULE_WORDS",
            doc: "Which rule raised a Drill late alarm, in words.",
            key: TsType::of::<AlarmRule>(),
            entries: || entries(alarm_rule_word),
        },
        WordMap {
            name: "MAIN_DOWN_REASON_WORDS",
            doc: "Why main is down, in words.",
            key: TsType::of::<MainDownReason>(),
            entries: || entries(main_down_reason_word),
        },
        WordMap {
            name: "ASK_KIND_WORDS",
            doc: "An ask's kind in words.",
            key: TsType::of::<AskKind>(),
            entries: || entries(ask_kind_word),
        },
        WordMap {
            name: "HARNESS_WORDS",
            doc: "A harness in words.",
            key: TsType::of::<Harness>(),
            entries: || entries(harness_word),
        },
        WordMap {
            name: "PROVIDER_WORDS",
            doc: "A provider in words: its mark's label.",
            key: TsType::of::<Provider>(),
            entries: || entries(provider_word),
        },
        WordMap {
            name: "ROLE_WORDS",
            doc: "An agent's kind in words.",
            key: TsType::of::<AgentRole>(),
            entries: || entries(role_word),
        },
        WordMap {
            name: "ROOM_TYPE_WORDS",
            doc: "What a room decides, in words.",
            key: TsType::of::<RoomType>(),
            entries: || entries(room_type_word),
        },
        WordMap {
            name: "TICKET_TYPE_WORDS",
            doc: "A ticket's Ticket type in words.",
            key: TsType::of::<TicketType>(),
            entries: || entries(ticket_type_word),
        },
        WordMap {
            name: "ROOM_KIND_WORDS",
            doc: "What a room runs, in words.",
            key: TsType::of::<RoomKind>(),
            entries: || entries(room_kind_word),
        },
        WordMap {
            name: "LIVENESS_WORDS",
            doc: "A thread's liveness in words.",
            key: TsType::of::<ThreadLiveness>(),
            entries: || entries(liveness_word),
        },
        WordMap {
            name: "QUEUED_REASON_WORDS",
            doc: "Why a ticket is QUEUED, in words.",
            key: TsType::of::<QueuedReason>(),
            entries: || entries(queued_reason_word),
        },
        WordMap {
            name: "STALLED_CAUSE_WORDS",
            doc: "Why a row is STALLED, in words.",
            key: TsType::of::<StalledCause>(),
            entries: || entries(stalled_cause_word),
        },
        WordMap {
            name: "READ_ONLY_WORDS",
            doc: "Why a room's Cards are read-only, in words.",
            key: TsType::of::<ReadOnlyReason>(),
            entries: || entries(read_only_word),
        },
    ]
}

/// Every single word `words.ts` exports.
pub const WORDS: [Word; 60] = [
    Word {
        name: "NEEDS_YOU",
        doc: "What a view adds while a ticket waits on Bernardo (CHIP-12).",
        text: NEEDS_YOU,
    },
    Word {
        name: "JOIN",
        doc: "What joins the parts of a composed line.",
        text: JOIN,
    },
    Word {
        name: "STATE_MERGED",
        doc: "Main's and the PR's state word once merged.",
        text: STATE_MERGED,
    },
    Word {
        name: "STATE_DOWN",
        doc: "Main's state word while it is down.",
        text: STATE_DOWN,
    },
    Word {
        name: "STATE_STOPPED_ON_ASK",
        doc: "Main's state word while an ask stops it.",
        text: STATE_STOPPED_ON_ASK,
    },
    Word {
        name: "STATE_DONE",
        doc: "Main's state word once its work is done.",
        text: STATE_DONE,
    },
    Word {
        name: "STATE_RUNNING",
        doc: "Main's state word otherwise.",
        text: STATE_RUNNING,
    },
    Word {
        name: "STATE_BEING_WRITTEN",
        doc: "The spec's state word while it is written.",
        text: STATE_BEING_WRITTEN,
    },
    Word {
        name: "STATE_NOT_OPEN_YET",
        doc: "The PR's state word before pr-open.",
        text: STATE_NOT_OPEN_YET,
    },
    Word {
        name: "STATE_OPEN",
        doc: "The PR's state word while open.",
        text: STATE_OPEN,
    },
    Word {
        name: "LABEL_JOIN",
        doc: "What joins a label to its text: main: …, push not sent: <reason>.",
        text: LABEL_JOIN,
    },
    Word {
        name: "SPACE",
        doc: "What joins a number to its word, and one word to the next, in a composed line.",
        text: SPACE,
    },
    Word {
        name: "AGE_MINUTES",
        doc: "An age's minutes: 6m.",
        text: AGE_MINUTES,
    },
    Word {
        name: "AGE_HOURS",
        doc: "An age's hours: 3h 20m.",
        text: AGE_HOURS,
    },
    Word {
        name: "AGE_DAYS",
        doc: "An age's days: 2d 4h.",
        text: AGE_DAYS,
    },
    Word {
        name: "BROKEN",
        doc: "A broken node's mark, in place of its state word.",
        text: BROKEN,
    },
    Word {
        name: "MAIN_LINE",
        doc: "Main's live line opens with it: main: <turn>.",
        text: MAIN_LINE,
    },
    Word {
        name: "TURN_UNKNOWN",
        doc: "Main's live line: the reach cannot say.",
        text: TURN_UNKNOWN,
    },
    Word {
        name: "NOTHING_WAITING",
        doc: "Main's live line: no ticket waits on main.",
        text: NOTHING_WAITING,
    },
    Word {
        name: "TICKET_WAITING",
        doc: "Main's live line: 1 ticket waiting, oldest 12m.",
        text: TICKET_WAITING,
    },
    Word {
        name: "TICKETS_WAITING",
        doc: "Main's live line: 2 tickets waiting, oldest 12m.",
        text: TICKETS_WAITING,
    },
    Word {
        name: "SUB_SESSIONS",
        doc: "Main's live line: Sub-sessions N of 10.",
        text: SUB_SESSIONS,
    },
    Word {
        name: "OF",
        doc: "Between a count and its cap: Sub-sessions 4 of 10.",
        text: OF,
    },
    Word {
        name: "PUSH_NOT_SENT",
        doc: "An alarm's line while its push was not sent: push not sent: <reason>.",
        text: PUSH_NOT_SENT,
    },
    Word {
        name: "PUSHES_OFF_EXPIRED",
        doc: "A device's line once its subscription expired.",
        text: PUSHES_OFF_EXPIRED,
    },
    Word {
        name: "PR_CHECK_FAILED",
        doc: "The PR node while the last check failed: PR check failed: <reason>.",
        text: PR_CHECK_FAILED,
    },
    Word {
        name: "LEGACY_CHIP",
        doc: "A Legacy effort's chip.",
        text: LEGACY_CHIP,
    },
    Word {
        name: "SETTLED_SHELF",
        doc: "The Settled shelf's name, at the foot of home and of the Sidebar.",
        text: SETTLED_SHELF,
    },
    Word {
        name: "SETTLED",
        doc: "A Settled effort's word: show's phase line.",
        text: SETTLED,
    },
    Word {
        name: "ABANDONED",
        doc: "An Abandoned effort's word: its chip and show's phase line.",
        text: ABANDONED,
    },
    Word {
        name: "VIA_CONVERSATION",
        doc: "An answer typed in a conversation.",
        text: VIA_CONVERSATION,
    },
    Word {
        name: "OTHER_PROVIDER_UNAVAILABLE",
        doc: "On a verdict whose Reviewer's other provider was not used.",
        text: OTHER_PROVIDER_UNAVAILABLE,
    },
    Word {
        name: "PERMISSION_PROMPT",
        doc: "A thread waiting on a permission prompt.",
        text: PERMISSION_PROMPT,
    },
    Word {
        name: "LEFT_OPEN",
        doc: "An open ask on a Finished effort.",
        text: LEFT_OPEN,
    },
    Word {
        name: "DRILL_LATE_ACTION",
        doc: "What Bernardo does about a Drill late alarm.",
        text: DRILL_LATE_ACTION,
    },
    Word {
        name: "QUIET_SUMMARY",
        doc: "The quiet-hours summary: N things wait for you.",
        text: QUIET_SUMMARY,
    },
    Word {
        name: "QUIET_SUMMARY_ONE",
        doc: "The same for one: 1 thing waits for you.",
        text: QUIET_SUMMARY_ONE,
    },
    Word {
        name: "HOLD_TO_ALLOW",
        doc: "A Consent ask's allowing button.",
        text: HOLD_TO_ALLOW,
    },
    Word {
        name: "NO_ETA_YET",
        doc: "What an ETA cell says while there is no ETA yet.",
        text: NO_ETA_YET,
    },
    Word {
        name: "SEND_QUEUED",
        doc: "A node's state word while its room's Send is queued (CHIP-17).",
        text: SEND_QUEUED,
    },
    Word {
        name: "WITH_THE_ROOM",
        doc: "A node's state word while its room has a Delivered Send it has not handled (CHIP-17).",
        text: WITH_THE_ROOM,
    },
    Word {
        name: "CARD_SENT",
        doc: "A Sent Card's chip (ADR 0046).",
        text: CARD_SENT,
    },
    Word {
        name: "YOUR_ANSWER_SENT",
        doc: "A Sent Card's option.",
        text: YOUR_ANSWER_SENT,
    },
    Word {
        name: "YOUR_ANSWER",
        doc: "His option once the room took it in.",
        text: YOUR_ANSWER,
    },
    Word {
        name: "YOU_SENT_THIS_IN",
        doc: "His option on a Card the room asked back on: you sent this in #3.",
        text: YOU_SENT_THIS_IN,
    },
    Word {
        name: "SEND_NUMBER",
        doc: "A Send's name, before its number: Send #3.",
        text: SEND_NUMBER,
    },
    Word {
        name: "SEND_FOOT_QUEUED",
        doc: "A Sent Card's foot while its Send is queued: Send #3 · queued.",
        text: SEND_FOOT_QUEUED,
    },
    Word {
        name: "SEND_FOOT_WITH_THE_ROOM",
        doc: "A Sent Card's foot once delivered: Send #3 · with the room since 14:02.",
        text: SEND_FOOT_WITH_THE_ROOM,
    },
    Word {
        name: "ANSWERED_IN",
        doc: "A taken-in Card's foot: Answered in Send #3 · taken in 14:03.",
        text: ANSWERED_IN,
    },
    Word {
        name: "TAKEN_IN",
        doc: "A taken-in Card's foot, before its time.",
        text: TAKEN_IN,
    },
    Word {
        name: "SEND_HANDLED",
        doc: "An asked-back Card's foot, after its Send: Send #3 handled · …",
        text: SEND_HANDLED,
    },
    Word {
        name: "ASKED_BACK",
        doc: "An asked-back Card's foot, after its Send's handled word.",
        text: ASKED_BACK,
    },
    Word {
        name: "CONTINUED_IN",
        doc: "A followed-up Card's foot: continued in 3.1.",
        text: CONTINUED_IN,
    },
    Word {
        name: "WORKING_ON",
        doc: "The room header's chip while the room works on an outstanding Send: working on Send #3.",
        text: WORKING_ON,
    },
    Word {
        name: "THREAD_NEW",
        doc: "The thread toggle's count since an asked-back Send: Thread (1 new).",
        text: THREAD_NEW,
    },
    Word {
        name: "STATE_BADGE_WORKING",
        doc: "A working effort's State badge, in words (ADR 0050).",
        text: state_badge_word(StateBadge::Working),
    },
    Word {
        name: "STATE_BADGE_MERGED",
        doc: "A merged effort's State badge, in words.",
        text: state_badge_word(StateBadge::Merged),
    },
    Word {
        name: "STATE_BADGE_BROKEN",
        doc: "A broken effort's State badge, in words.",
        text: state_badge_word(StateBadge::Broken),
    },
    Word {
        name: "STATE_BADGE_OFFLINE",
        doc: "The State badge of an effort whose Environment is offline, in words.",
        text: state_badge_word(StateBadge::Offline),
    },
    Word {
        name: "WAITING_ON_YOU",
        doc: "An effort row's Count, after its number: 2 waiting on you (CHIP-17).",
        text: WAITING_ON_YOU,
    },
];

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use std::collections::BTreeSet;

    use super::*;
    use strum::VariantArray;

    fn map(name: &str) -> Vec<(&'static str, &'static str)> {
        let maps = word_maps();
        let found = maps.iter().find(|m| m.name == name).unwrap();
        (found.entries)()
    }

    /// The Banner titles, keyed by the kind as the API writes it (BAN-12).
    #[test]
    fn banner_titles_are_keyed_by_kind() {
        assert_eq!(
            map("BANNER_TITLES"),
            [
                ("main-down", "Main down"),
                ("drill-late", "Drill late"),
                ("harness-unverified", "Harness unverified"),
                ("missing-capabilities", "Missing capabilities"),
                ("merged", "Merged"),
                ("history", "History"),
            ]
        );
    }

    /// The words a view composes from other maps, as the spec writes them.
    #[test]
    fn maps_carry_the_specs_words() {
        let rows = [
            ("PHASE_WORDS", "ready-to-start", "ready to start"),
            ("ALARM_RULE_WORDS", "ring", "no turn after a ring"),
            ("MAIN_DOWN_REASON_WORDS", "t3-silent", "T3 does not answer"),
            ("ASK_KIND_WORDS", "secret", "Secret Card"),
            ("ASK_KIND_WORDS", "consent", "Consent ask"),
            ("HARNESS_WORDS", "claude-t3", "Claude in T3"),
            ("PROVIDER_WORDS", "openai", "OpenAI"),
            (
                "QUEUED_REASON_WORDS",
                "cap",
                "waiting for a free Sub-session",
            ),
            (
                "QUEUED_REASON_WORDS",
                "openai-slot",
                "waiting for the OpenAI lane slot",
            ),
            ("LIVENESS_WORDS", "prompt", "waiting on you in T3"),
            ("READ_ONLY_WORDS", "legacy", "a matt-board effort"),
            ("TICKET_TYPE_WORDS", "research", "Research"),
            ("TICKET_TYPE_WORDS", "build", "Build"),
            ("TICKET_TYPE_WORDS", "experience", "Experience"),
            ("ROOM_KIND_WORDS", "grilling", "Grilling"),
            ("ROOM_KIND_WORDS", "prototype", "Prototype"),
        ];
        for (name, key, word) in rows {
            let entries = map(name);
            let found = entries.iter().find(|(k, _)| *k == key);
            assert_eq!(found.map(|(_, w)| *w), Some(word), "{name}.{key}");
        }
    }

    /// Every map has one non-empty word per value, keys unique; every map
    /// and word name is unique across `words.ts`.
    #[test]
    fn every_map_covers_its_vocabulary_once() {
        let mut names = BTreeSet::new();
        for m in word_maps() {
            assert!(names.insert(m.name), "{} twice", m.name);
            let entries = (m.entries)();
            assert!(!entries.is_empty(), "{}", m.name);
            let keys: BTreeSet<_> = entries.iter().map(|(k, _)| *k).collect();
            assert_eq!(keys.len(), entries.len(), "{} repeats a key", m.name);
            for (key, word) in entries {
                assert!(!word.is_empty() && !word.contains('\n'), "{}.{key}", m.name);
            }
        }
        for w in WORDS {
            assert!(names.insert(w.name), "{} twice", w.name);
            assert!(!w.text.is_empty(), "{}", w.name);
        }
    }

    /// The State badge's words (ADR 0050): one per badge, as the Sidebar
    /// row's accessible name and tooltip say its state, each exported once.
    #[test]
    fn state_badge_words() {
        let rows = [
            (StateBadge::Working, "working", "STATE_BADGE_WORKING"),
            (StateBadge::Merged, "merged", "STATE_BADGE_MERGED"),
            (StateBadge::Broken, "broken", "STATE_BADGE_BROKEN"),
            (StateBadge::Offline, "offline", "STATE_BADGE_OFFLINE"),
        ];
        assert_eq!(rows.len(), StateBadge::VARIANTS.len());
        for (badge, word, name) in rows {
            assert_eq!(state_badge_word(badge), word, "{name}");
            let exported = WORDS.iter().find(|w| w.name == name);
            assert_eq!(exported.map(|w| w.text), Some(word), "{name}");
        }
        let count = WORDS.iter().find(|w| w.name == "WAITING_ON_YOU");
        assert_eq!(count.map(|w| w.text), Some("waiting on you"));
    }

    #[test]
    fn composed_words() {
        assert_eq!(
            push_not_sent_text("pushes are off"),
            "push not sent: pushes are off"
        );
        assert_eq!(
            pr_check_failed_text("gh timed out"),
            "PR check failed: gh timed out"
        );
        assert_eq!(quiet_summary_text(1), "1 thing waits for you");
        assert_eq!(quiet_summary_text(3), "3 things wait for you");
    }
}
