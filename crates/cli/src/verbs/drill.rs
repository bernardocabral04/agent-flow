//! `agent-flow drill <effort>`
//!
//! The drill, with a result code (ADR 0016, 0017, 0019; VRB-14): one row per
//! subject (the effort, each ticket, each room, Orch and Reviewer) with its
//! diagnosis, its reason and the action it asks, from the compiler's drill
//! (`agent_flow_compiler::drill`). It prints, on stdout, in this order:
//!
//! - `DRILL <effort> result <code>: <a> to act, <u> unknown, <f> fine`;
//! - zero or more `WARN` lines (none changes a row by itself);
//! - the `RECORD` block, only when the result differs from the caller's last
//!   drill record (its code, or the set of its `ACT` and `ASK` rows by
//!   subject, diagnosis, rung and stray paths, never the reason's text; no
//!   record yet counts as code 0 with no rows): `RECORD agent-flow status
//!   --effort <effort> --as <writer> drill <code>`, its rows on stdin as a
//!   quoted here-document, `<<'JSON'`, then the JSON line and `JSON`, so the
//!   block runs in a shell as printed, with no escaping (spec "The drill
//!   verb's two bugs");
//! - the rows, `ACT|ASK|ok <subject> <kind> <DIAGNOSIS>[ rung <n>] — <reason>[
//!   → <action>]`: every `ACT` row (one that asks for an action) in main's
//!   order (below), then every `ASK` row (`UNKNOWN`), then every `ok` row,
//!   the effort's first;
//! - one closing `THEN` line.
//!
//! **Main's order** of the `ACT` rows, by class, then the effort's row, then
//! the drill's own subject order: 1 a re-spawn (`OFFLINE`, or rung 2);
//! 2 a wake (`UNATTENDED-STEP`, `STALLED`, `QUIET`, `OVERRUN`, `STRAYED`);
//! 3 a reply (`AWAITING-MAIN`, `BLOCKED`); 4 a stop (`LINGERING`);
//! 5 `OWNS-MISSING`; 6 `DISPATCHABLE`; 7 `ACCEPTED-UNMERGED`, the oldest
//! `accepted` first; 8 `READY-UNREVIEWED`; 9 rung 3, the hard stop; 10 the
//! rest (`PARKED`, `UNKNOWN`'s probe never: it is an `ASK` row).
//!
//! **The result code**: 1 when a row asks for an action; else 2 when a row is
//! `UNKNOWN`; else 0. Every failure exits 2 with one stderr line and nothing
//! on stdout: an `Instance` refused, no such effort, an effort that cannot be
//! read, or the drill bound ([`DRILL_BOUND`]) passed: one [`DrillRefused`]
//! each, its `DrillBoundPassed` among them (VRB-5, VRB-14). A panic, a lane's
//! git thread's included, reaches `main`, which prints one line and exits 2.
//!
//! **The caller**: an Orch when `T3CODE_THREAD_ID` names an attached Orch's
//! thread, otherwise main. An Orch's drill is its Group's (spec user story
//! 140): only the rows of its Group's tickets and their Reviewers, and its
//! `RECORD` block writes the Orch's own Record, compared with its own last
//! drill record.
//!
//! **What it reads**: the T3 facts through `daemon_client::ask_facts`, with
//! its instance's answer wait; with no answer (or a refusal) it compiles
//! with no facts and prints a `WARN` naming the wait (VRB-6). The live model
//! through `live_model` (VRB-13); the effort's Records, folded once here, for
//! what the drill reads beyond the model (`DrillRecords::of`); and each
//! attached lane's worktree through git (`programs::git`), the lanes read
//! together, each inside its own bound. The model and the Records are two
//! reads of the same journals; a write landing between them shows in the
//! next drill. It writes nothing and sends nothing.
//! A closed stdout (`| head -1`) stops its output and keeps its code (RS-4,
//! `Io::out`).

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::panic::resume_unwind;
use std::time::Instant;

use agent_flow_compiler::compile::fold_records;
use agent_flow_compiler::drill::{DrillFacts, DrillRecords, LaneFiles, drill};
use agent_flow_compiler::fold_room::fold_room;
use agent_flow_compiler::fold_status::DrillRecord;
use agent_flow_compiler::graph::one_line;
use agent_flow_compiler::ownership::{Agents, agents_of};
use agent_flow_schema::error::InvalidValue;
use agent_flow_schema::model::{DrillRowView, EffortModel, ModelNode, SubjectKind};
use agent_flow_schema::status_record::MAX_STRAYS;
use agent_flow_schema::vocab::{
    AgentRole, Diagnosis, DrillSubject, EffortId, Line, RepoPath, Rung, SubjectRef, TicketId,
    TicketState, Writer, WriterRole,
};
use agent_flow_store::instance::Instance;
use agent_flow_store::live::{LiveRefused, live_model};
use agent_flow_store::sources::{SourcesError, read_records};
use serde::Serialize;

use crate::daemon_client::{ask_facts, wait_text};
use crate::io::{Exit, Io};
use crate::programs::git::{self, LANE_GIT_BOUND};
use crate::refusal::failer;
use crate::verbs::open::THREAD_VAR;

/// A command line the docs print, parsed before it prints (VRB-9).
pub const EXAMPLE: &str = "drill acme-2026-12-12";

/// The whole verb answers within this, in real time, or fails with exit 2;
/// the instance's answer wait is under it (`MAX_TEST_ANSWER_WAIT`).
pub const DRILL_BOUND: std::time::Duration = std::time::Duration::from_secs(10);

/// VRB-14's "could not answer in full": every failure of the drill.
const NO_ANSWER: Exit = Exit(2);

/// The here-document's delimiter: the docs' own (`<<'JSON'`).
const HEREDOC: &str = "JSON";

/// The closing line, by what the drill found.
const THEN_ACT: &str = "do every RECORD and ACT line above, top to bottom, this turn; do what every ASK row says; then run the drill again.";
const THEN_ASK: &str =
    "run the RECORD block if there is one and do what every ASK row says; this drill is not clean.";
const THEN_RECORD: &str =
    "run the RECORD block; drill again after every merge and before you end any turn.";
const THEN_CLEAN: &str =
    "nothing to do; drill again after every merge and before you end any turn.";

/// The effort to drill.
#[derive(Debug, clap::Args)]
pub struct Args {
    /// The effort.
    pub effort: EffortId,
}

/// Why the drill could not answer (VRB-5): each one line, every one exit 2
/// (VRB-14). The live model's and the Records' refusals go up through it
/// with `?`.
#[derive(Debug, thiserror::Error)]
pub enum DrillRefused {
    /// The whole verb ran past [`DRILL_BOUND`].
    #[error("the drill of {effort} passed its {} bound", wait_text(DRILL_BOUND))]
    DrillBoundPassed {
        /// The effort drilled.
        effort: EffortId,
    },
    /// No effort, a broken one, the `Instance` or the compiler refused.
    #[error("{0}")]
    Live(#[from] LiveRefused),
    /// The effort's Records could not be read.
    #[error("{0}")]
    Records(#[from] SourcesError),
    /// A lane's git failure made no one line.
    #[error("a lane's git failure is no line: {0}")]
    GitLine(#[from] InvalidValue),
    /// The RECORD block's rows did not serialise.
    #[error("the RECORD block's rows: {0}")]
    RecordRows(#[from] serde_json::Error),
}

/// One drill's lines and its result code.
struct Answer {
    lines: Vec<String>,
    code: Exit,
}

/// Drills the effort and prints its report; the code is the drill's.
pub fn run(args: Args, io: &mut Io) -> Exit {
    let Args { effort } = args;
    let fail = failer(io, "drill").code(NO_ANSWER);
    let instance = match io.instance() {
        Ok(instance) => instance.clone(),
        Err(err) => return fail.fail(err),
    };
    let caller_thread = io.env.get(THREAD_VAR).cloned();
    match answer(&instance, &effort, caller_thread.as_deref()) {
        Ok(Answer { lines, code }) => {
            for line in lines {
                io.out(&line);
            }
            code
        }
        Err(refused) => fail.fail(refused),
    }
}

/// The drill of `effort`, as `caller_thread` runs it, within [`DRILL_BOUND`].
fn answer(
    instance: &Instance,
    effort: &EffortId,
    caller_thread: Option<&str>,
) -> Result<Answer, DrillRefused> {
    let until = Instant::now() + DRILL_BOUND;
    let wait = instance.answer_wait();
    // No answer, or a refusal: no facts, never a down main (VRB-6).
    let (facts, warn) = match ask_facts(instance, Some(effort), wait) {
        Ok(facts) => (Some(facts), None),
        Err(err) => (
            None,
            Some(format!(
                "{err}: no T3 facts, so no thread's liveness is read"
            )),
        ),
    };
    let model = live_model(instance, effort, facts.as_ref())?;
    let sources = read_records(instance, effort)?;
    let folds = fold_records(&sources, None);
    let rooms: Vec<_> = sources
        .rooms
        .iter()
        .map(|source| (fold_room(source, effort, None).folded, source))
        .collect();
    let records = DrillRecords::of(&folds.set, rooms.iter().map(|(f, s)| (f, *s)));
    let agents = agents_of(&folds.set);
    let files = lane_files(&agents, until)?;
    if Instant::now() > until {
        return Err(DrillRefused::DrillBoundPassed {
            effort: effort.clone(),
        });
    }
    let rows = drill(&DrillFacts {
        model: &model,
        t3: facts.as_ref(),
        now: model.at,
        files,
        records: &records,
    });
    let writer = caller(caller_thread, &agents);
    let rows = match writer.role() {
        WriterRole::Orch(name) => group_rows(&model, name, rows),
        WriterRole::Main | WriterRole::Room(_) => rows,
    };
    let last = folds
        .set
        .record(&writer)
        .and_then(|record| record.drills.last());
    let report = Report::new(effort, &model, rows, warn.into_iter().collect());
    Ok(Answer {
        lines: report.lines(&writer, last)?,
        code: Exit(report.code),
    })
}

// ---------------------------------------------------------------------------
// The sources

/// Each attached lane's worktree, read through git, by its ticket; the lanes
/// read together, each inside [`LANE_GIT_BOUND`] and the drill's `until`. A
/// lane with no worktree, branch or base on record is not read: the drill
/// names that itself. A lane's thread that panics panics the drill, which
/// `main` ends with one line and exit 2 (VRB-14).
fn lane_files(
    agents: &Agents,
    until: Instant,
) -> Result<BTreeMap<TicketId, LaneFiles>, DrillRefused> {
    let lanes: Vec<_> = agents
        .attached
        .iter()
        .map(|a| &a.attach)
        .filter(|a| a.role == AgentRole::Lane)
        .filter_map(|a| {
            Some((
                a.ticket.clone(),
                git::Address {
                    worktree: a.worktree.clone()?,
                    branch: a.branch.clone()?,
                    base: a.base.clone()?,
                },
            ))
        })
        .collect();
    std::thread::scope(|scope| {
        let reads: Vec<_> = lanes
            .into_iter()
            .map(|(ticket, address)| {
                scope.spawn(move || -> Result<_, DrillRefused> {
                    let left = until.saturating_duration_since(Instant::now());
                    let files = match git::lane_git(&address, left.min(LANE_GIT_BOUND)) {
                        Ok(read) => LaneFiles::Read(read),
                        Err(err) => LaneFiles::Unread(one_line(&err.to_string())?),
                    };
                    Ok((ticket, files))
                })
            })
            .collect();
        reads
            .into_iter()
            .map(|read| read.join().unwrap_or_else(|panic| resume_unwind(panic)))
            .collect()
    })
}

/// Who runs the drill: an Orch when `T3CODE_THREAD_ID` names an attached
/// Orch's thread, otherwise main.
fn caller(thread: Option<&str>, agents: &Agents) -> Writer {
    let Some(thread) = thread else {
        return Writer::main();
    };
    agents
        .attached
        .iter()
        .map(|a| &a.attach)
        .find(|a| {
            a.role == AgentRole::Orch && a.thread.as_ref().is_some_and(|t| t.as_str() == thread)
        })
        .map_or_else(Writer::main, |a| Writer::orch(&a.name))
}

/// The rows of an Orch's Group: its tickets' rows and their Reviewers'.
fn group_rows(model: &EffortModel, orch: &str, rows: Vec<DrillRowView>) -> Vec<DrillRowView> {
    let group: Vec<&TicketId> = model
        .nodes
        .iter()
        .filter_map(|node| match node {
            ModelNode::Ticket(t) if t.group.as_ref().is_some_and(|g| g.as_str() == orch) => {
                Some(&t.id)
            }
            _ => None,
        })
        .collect();
    rows.into_iter()
        .filter(|row| match row.subject.parts() {
            SubjectRef::Ticket(t) | SubjectRef::Reviewer(t) => group.contains(&&t),
            SubjectRef::Main | SubjectRef::Orch(_) => false,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// The report

/// What a row asks: an action (`ACT`), an answer the drill could not find
/// (`ASK`, an `UNKNOWN` row), or nothing (`ok`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Tag {
    Act,
    Ask,
    Ok,
}

impl Tag {
    fn of(row: &DrillRowView) -> Self {
        if row.diagnosis == Diagnosis::Unknown {
            Self::Ask
        } else if row.diagnosis.asks_main() && row.action.is_some() {
            Self::Act
        } else {
            Self::Ok
        }
    }

    const fn word(self) -> &'static str {
        match self {
            Self::Act => "ACT",
            Self::Ask => "ASK",
            Self::Ok => "ok",
        }
    }
}

/// One drill's answer, its rows in the printed order.
struct Report<'a> {
    effort: &'a EffortId,
    code: u8,
    rows: Vec<(Tag, DrillRowView)>,
    warnings: Vec<String>,
}

impl<'a> Report<'a> {
    fn new(
        effort: &'a EffortId,
        model: &EffortModel,
        rows: Vec<DrillRowView>,
        warnings: Vec<String>,
    ) -> Self {
        let accepted = accepted_at(model);
        let mut rows: Vec<(usize, Tag, DrillRowView)> = rows
            .into_iter()
            .enumerate()
            .map(|(i, row)| (i, Tag::of(&row), row))
            .collect();
        rows.sort_by_key(|(i, tag, row)| {
            let class = if *tag == Tag::Act { class_of(row) } else { 0 };
            let acceptance = if class == 7 {
                accepted.get(&row.subject).copied()
            } else {
                None
            };
            (
                *tag,
                class,
                acceptance,
                Reverse(row.subject.as_str() == "main"),
                *i,
            )
        });
        let has = |want: Tag| rows.iter().any(|(_, tag, _)| *tag == want);
        let code = if has(Tag::Act) {
            1
        } else if has(Tag::Ask) {
            2
        } else {
            0
        };
        Self {
            effort,
            code,
            rows: rows.into_iter().map(|(_, tag, row)| (tag, row)).collect(),
            warnings,
        }
    }

    fn count(&self, want: Tag) -> usize {
        self.rows.iter().filter(|(tag, _)| *tag == want).count()
    }

    /// Every line, in the order the module doc gives; the one line why not
    /// when its rows do not serialise.
    fn lines(
        &self,
        writer: &Writer,
        last: Option<&DrillRecord>,
    ) -> Result<Vec<String>, DrillRefused> {
        let mut out = vec![format!(
            "DRILL {} result {}: {} to act, {} unknown, {} fine",
            self.effort,
            self.code,
            self.count(Tag::Act),
            self.count(Tag::Ask),
            self.count(Tag::Ok)
        )];
        out.extend(self.warnings.iter().map(|w| format!("WARN {w}")));
        let record = match self.differs(last) {
            true => Some(self.record(writer)?),
            false => None,
        };
        if let Some(block) = &record {
            out.extend(block.iter().cloned());
        }
        out.extend(self.rows.iter().map(|(tag, row)| row_line(*tag, row)));
        let then = match (self.code, &record) {
            (1, _) => THEN_ACT,
            (2, _) => THEN_ASK,
            (_, Some(_)) => THEN_RECORD,
            (_, None) => THEN_CLEAN,
        };
        out.push(format!("THEN {then}"));
        Ok(out)
    }

    /// The rows a drill record lists: every `ACT` and `ASK` row.
    fn recorded(&self) -> impl Iterator<Item = &DrillRowView> {
        self.rows
            .iter()
            .filter(|(tag, _)| *tag != Tag::Ok)
            .map(|(_, row)| row)
    }

    /// Whether the result differs from the last drill record (none: code 0,
    /// no rows): its code, or its rows by subject, diagnosis, rung and stray
    /// paths, never the reason's text.
    fn differs(&self, last: Option<&DrillRecord>) -> bool {
        let (code, then) = match last {
            Some(record) => (
                record.code.get(),
                record
                    .rows
                    .iter()
                    .map(|r| identity(&r.subject, r.diagnosis, r.rung, r.strays.as_deref()))
                    .collect(),
            ),
            None => (0, Vec::new()),
        };
        let now: Vec<_> = self
            .recorded()
            .map(|r| identity(&r.subject, r.diagnosis, r.rung, Some(recorded_strays(r))))
            .collect();
        code != self.code || sorted(now) != sorted(then)
    }

    /// The `RECORD` block: the command, then its rows on stdin as a quoted
    /// here-document (none for no rows).
    fn record(&self, writer: &Writer) -> Result<Vec<String>, DrillRefused> {
        let command = format!(
            "RECORD agent-flow status --effort {} --as {} drill {}",
            self.effort,
            writer.as_str(),
            self.code
        );
        let rows: Vec<RecordRow<'_>> = self.recorded().map(RecordRow::of).collect();
        if rows.is_empty() {
            return Ok(vec![command]);
        }
        let json = serde_json::to_string(&rows)?;
        Ok(vec![
            format!("{command} <<'{HEREDOC}'"),
            json,
            HEREDOC.to_owned(),
        ])
    }
}

/// A row's identity in a drill record: subject, diagnosis, rung and stray
/// paths (sorted).
fn identity(
    subject: &DrillSubject,
    diagnosis: Diagnosis,
    rung: Option<Rung>,
    strays: Option<&[RepoPath]>,
) -> (String, Diagnosis, Option<u8>, Vec<String>) {
    let mut strays: Vec<String> = strays
        .unwrap_or_default()
        .iter()
        .map(|p| p.as_str().to_owned())
        .collect();
    strays.sort();
    (
        subject.as_str().to_owned(),
        diagnosis,
        rung.map(Rung::get),
        strays,
    )
}

fn sorted<T: Ord>(mut items: Vec<T>) -> Vec<T> {
    items.sort();
    items.dedup();
    items
}

/// One row of the `RECORD` block, as main types it (`DrillRequestRow`'s
/// fields, the subject by its label).
#[derive(Serialize)]
struct RecordRow<'r> {
    subject: String,
    diagnosis: Diagnosis,
    #[serde(skip_serializing_if = "Option::is_none")]
    rung: Option<Rung>,
    #[serde(skip_serializing_if = "<[RepoPath]>::is_empty")]
    strays: &'r [RepoPath],
    reason: &'r Line,
}

impl<'r> RecordRow<'r> {
    fn of(row: &'r DrillRowView) -> Self {
        Self {
            subject: row.subject.label(),
            diagnosis: row.diagnosis,
            rung: row.rung,
            strays: recorded_strays(row),
            reason: &row.reason,
        }
    }
}

/// The stray paths a drill record keeps of a row: at most `MAX_STRAYS`,
/// the most a record takes.
fn recorded_strays(row: &DrillRowView) -> &[RepoPath] {
    &row.strays[..row.strays.len().min(MAX_STRAYS)]
}

/// An `ACT` row's class in main's order, 1 to 10 (the module doc).
fn class_of(row: &DrillRowView) -> u8 {
    let rung = row.rung.map(Rung::get);
    if rung == Some(3) {
        return 9;
    }
    if row.diagnosis == Diagnosis::Offline || rung == Some(2) {
        return 1;
    }
    match row.diagnosis {
        Diagnosis::UnattendedStep
        | Diagnosis::Stalled
        | Diagnosis::Quiet
        | Diagnosis::Overrun
        | Diagnosis::Strayed => 2,
        Diagnosis::AwaitingMain | Diagnosis::Blocked => 3,
        Diagnosis::Lingering | Diagnosis::TickMissing | Diagnosis::TickExpiring => 4,
        Diagnosis::OwnsMissing => 5,
        Diagnosis::Dispatchable => 6,
        Diagnosis::AcceptedUnmerged => 7,
        Diagnosis::ReadyUnreviewed => 8,
        Diagnosis::Unknown
        | Diagnosis::Starting
        | Diagnosis::Offline
        | Diagnosis::RequiresAttention
        | Diagnosis::Queued
        | Diagnosis::Parked
        | Diagnosis::Ok => 10,
    }
}

/// When each accepted ticket was accepted, by its drill subject.
fn accepted_at(model: &EffortModel) -> BTreeMap<DrillSubject, agent_flow_schema::vocab::EpochMs> {
    model
        .nodes
        .iter()
        .filter_map(|node| match node {
            ModelNode::Ticket(t) => t.recorded.as_ref().and_then(|r| {
                (r.state == TicketState::Accepted)
                    .then(|| DrillSubject::try_from(t.id.as_str()).map(|subject| (subject, r.at)))
            }),
            _ => None,
        })
        .filter_map(Result::ok)
        .collect()
}

/// One row as printed: `ACT|ASK|ok <subject> <kind> <DIAGNOSIS>[ rung <n>] —
/// <reason>[ → <action>]`; an `ok` row prints no action.
fn row_line(tag: Tag, row: &DrillRowView) -> String {
    let kind = row.kind.map_or("row", |k: SubjectKind| k.into());
    let rung = row
        .rung
        .map(|r| format!(" rung {}", r.get()))
        .unwrap_or_default();
    let action = match tag {
        Tag::Ok => String::new(),
        Tag::Act | Tag::Ask => format!(" → {}", row.action.as_ref().map_or("none", |a| a.as_str())),
    };
    let diagnosis: &'static str = row.diagnosis.into();
    format!(
        "{} {} {kind} {diagnosis}{rung} — {}{action}",
        tag.word(),
        row.subject.label(),
        row.reason
    )
}
