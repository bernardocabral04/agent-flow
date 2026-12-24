//! Liveness (ADR 0006, 0030, 0033; spec "Liveness"): the T3 reach's facts
//! read against the effort's Records, computed live and never recorded.
//! [`read_liveness`] interprets [`T3Facts`] into what the model shows: each
//! thread's [`ThreadLiveness`] and "Open in T3" link, main's turn, Main down
//! and the model's [`Liveness`]. `crate::compile` places each part on its
//! node, agent and room; a scrubbed, Legacy or fact-less compile never calls
//! it.
//!
//! **The Liveness table**, one thread at a time ([`thread_liveness`]):
//!
//! | Thread state | Reads as |
//! |---|---|
//! | archived, or missing (the shell does not show it) | offline |
//! | a pending runtime request (a permission prompt) | `prompt`: waiting on a person in T3, for any thread |
//! | `running`, `starting`, `queued`, `preparing` | in a turn |
//! | `idle`, `completed` | idle |
//! | `waiting` (the t3 crate reads T3's `completed` with awaited background work as it, too) | idle with work in the background |
//! | `failed` on an API error | `STALLED` (cause "API error") |
//! | `failed` whose cause the reach cannot read | `UNKNOWN`, never guessed |
//! | any other `failed`, `interrupted`, `cancelled` | offline |
//!
//! "With no later run" needs no rule: a later run is a new run state. While
//! T3 does not answer the reach, no thread can be read: each reads offline,
//! since T3 went silent.
//!
//! **Since** ([`ThreadRead::since`]): a prompt since T3 raised its request
//! (T3's own time for it; when T3 gave none, since its item count last moved,
//! which the request moves); a missing thread since the reach's view began
//! (the moment it first folded T3's shell in this daemon's run,
//! [`T3Facts::began`], however empty the shell); any other state since the thread took its run
//! state. The attention set orders prompts by it.
//!
//! **Main down** ([`MainDown`]): T3 does not answer the reach (since it went
//! silent), or main's thread is missing (since the reach first saw it gone;
//! one it never saw, since its view began), archived (since the reach first
//! saw it archived) or failed, an API error included (since it took that run
//! state). Each `since` is the moment it went down, so the 3-minute alarm
//! never fires early.
//! An idle main is not down, nor an interrupted or cancelled one: a message
//! resumes it. Only an Environment the Board can reach raises it: this
//! daemon's own.
//!
//! **Linked**: T3 answers and shows main's thread, not archived.
//! **Main's turn**: in a turn or idle since its run state began; the reach
//! cannot say while main is down.
//! **Main's harness**: its address's Harness, verified when the
//! Environment's last verification of it passed on the T3 version the
//! reach reads now. `running` is that T3 version in words
//! (`words::versions_text`), `None` while the reach reads none; the reach
//! does not say which harness version runs. A newer T3 than the last
//! verification shows Harness unverified, which blocks nothing.
//!
//! What the drill reads beyond this (an owed reply from the last assistant
//! message, a running step from when the reach first saw it, `QUIET` from the
//! item count) is on each [`ThreadFacts`] as the reach builds it; its rules
//! and thresholds are the drill's (`crate::drill`).
//!
//! Ported from matt-board's `test/seam1/30-liveness.test.ts`, rewritten onto
//! T3 thread state: the Mod's links and Lineages are gone, a thread id is
//! the address (ADR 0030).

use std::collections::BTreeMap;

use agent_flow_schema::journal::{AgentModel, RecordAddress};
use agent_flow_schema::model::{
    HarnessCheck, Liveness, MainDownReason, MainTurn, ThreadLiveness, WebLink,
};
use agent_flow_schema::socket::{FailureCause, T3Facts, ThreadFacts, ThreadRun};
use agent_flow_schema::vocab::{EpochMs, Line, ThreadId};
use agent_flow_schema::words::versions_text;

use crate::compile::HarnessResult;

/// What liveness reads from.
#[derive(Debug, Clone, Copy)]
pub struct LivenessInputs<'a> {
    /// The T3 reach's facts now.
    pub facts: &'a T3Facts,
    /// Main's address now; `None` on an effort whose main has no thread.
    pub main: Option<&'a RecordAddress>,
    /// Every thread the effort's Records name: its rooms', Orchs', lanes'
    /// and Reviewers'.
    pub threads: &'a [ThreadId],
    /// The Environment's last Harness verification, per Harness.
    pub harness: &'a [HarnessResult],
    /// The daemon's clock.
    pub now: EpochMs,
}

/// One thread as the T3 reach reads it now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadRead {
    /// How it reads.
    pub liveness: ThreadLiveness,
    /// "Open in T3".
    pub t3: Option<WebLink>,
    /// Its provider and model, when T3 says.
    pub agent: Option<AgentModel>,
    /// When its current state began: a pending runtime request since it was
    /// raised, any other wait since the thread last turned to it. Next for
    /// you orders by it (tickets 47, 51); ticket 51 fills it from the facts.
    pub since: EpochMs,
    /// Its launcher's thread, when T3 shows one: a room belongs to its
    /// effort when it is main's (spec "The address").
    pub parent: Option<ThreadId>,
}

/// Main down: since when, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MainDown {
    /// Since when.
    pub since: EpochMs,
    /// Why.
    pub reason: MainDownReason,
}

/// What liveness gives the model.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LiveRead {
    /// The model's liveness.
    pub liveness: Option<Liveness>,
    /// Main's thread.
    pub main: Option<ThreadRead>,
    /// Main's turn, for main's live line.
    pub main_turn: Option<MainTurn>,
    /// Main down, while it is.
    pub main_down: Option<MainDown>,
    /// Each thread of [`LivenessInputs::threads`] the reach reads.
    pub threads: BTreeMap<ThreadId, ThreadRead>,
}

/// The Liveness table over the T3 facts. Pure.
pub fn read_liveness(inputs: &LivenessInputs<'_>) -> LiveRead {
    let facts = inputs.facts;
    let view = View::of(facts);
    let threads = inputs
        .threads
        .iter()
        .map(|thread| (thread.clone(), view.read(thread)))
        .collect();
    let main_facts = inputs.main.and_then(|a| view.find(&a.thread_id));
    let main_down = main_down(&view, inputs.main.map(|a| &a.thread_id));
    let main_turn = match (&main_down, main_facts) {
        (None, Some(f)) => Some(turn(f)),
        _ => Some(MainTurn::Unknown),
    };
    let harness = inputs.main.map(|address| {
        let running_t3 = facts.t3_version.as_ref();
        HarnessCheck {
            harness: address.harness,
            running: running_t3
                .and_then(|t3| Line::try_from(versions_text(None, t3.as_str())).ok()),
            verified: inputs.harness.iter().any(|r| {
                r.harness == address.harness
                    && r.passed
                    && running_t3.is_none_or(|t3| *t3 == r.t3_version)
            }),
        }
    });
    let liveness = Liveness {
        t3_answers: facts.answers,
        linked: facts.answers && main_facts.is_some_and(|f| !f.archived),
        main_live: main_down.is_none(),
        main_down_since: main_down.as_ref().map(|d| d.since),
        harness,
    };
    LiveRead {
        liveness: Some(liveness),
        main: inputs.main.map(|a| view.read(&a.thread_id)),
        main_turn,
        main_down,
        threads,
    }
}

/// One thread's row of the Liveness table (see the module doc). Pure.
pub const fn thread_liveness(facts: &ThreadFacts) -> ThreadLiveness {
    if facts.archived {
        return ThreadLiveness::Offline;
    }
    if facts.pending_runtime_request {
        return ThreadLiveness::Prompt;
    }
    if facts.run.in_turn() {
        return ThreadLiveness::InTurn;
    }
    match facts.run {
        ThreadRun::Idle | ThreadRun::Completed => ThreadLiveness::Idle,
        ThreadRun::Waiting => ThreadLiveness::Background,
        ThreadRun::Failed => match facts.failure {
            Some(FailureCause::ApiError) => ThreadLiveness::Stalled,
            Some(FailureCause::Other) => ThreadLiveness::Offline,
            Some(FailureCause::Unreadable) | None => ThreadLiveness::Unknown,
        },
        // `interrupted`, `cancelled`; the states in a turn returned above.
        _ => ThreadLiveness::Offline,
    }
}

/// The reach's facts, by thread.
struct View<'a> {
    facts: &'a T3Facts,
    by_thread: BTreeMap<&'a ThreadId, &'a ThreadFacts>,
}

impl<'a> View<'a> {
    fn of(facts: &'a T3Facts) -> Self {
        Self {
            facts,
            by_thread: facts.threads.iter().map(|t| (&t.thread, t)).collect(),
        }
    }

    /// A thread the shell shows.
    fn find(&self, thread: &ThreadId) -> Option<&'a ThreadFacts> {
        self.by_thread.get(thread).copied()
    }

    /// Since when T3 has not answered.
    fn silent_since(&self) -> EpochMs {
        self.facts.silent_since.unwrap_or(self.facts.at)
    }

    /// Since when `thread` is missing: when the reach first saw it gone; for
    /// one it never saw, when its view began.
    fn missing_since(&self, thread: Option<&ThreadId>) -> EpochMs {
        self.facts
            .missing
            .iter()
            .find(|m| Some(&m.thread) == thread)
            .map_or_else(|| self.began(), |m| m.since)
    }

    /// When the reach's view began: the moment it first folded T3's shell
    /// in this daemon's run, a fixed moment however empty the shell; on
    /// facts that do not carry it, the first thread it saw, and only then
    /// the facts' moment. Never the moment of the current pass while the
    /// reach says when its view began (ticket 49).
    fn began(&self) -> EpochMs {
        self.facts
            .began
            .or_else(|| self.facts.threads.iter().map(|t| t.first_seen).min())
            .unwrap_or(self.facts.at)
    }

    /// One thread as the model shows it.
    fn read(&self, thread: &ThreadId) -> ThreadRead {
        let found = self.find(thread);
        let (liveness, since) = match found {
            _ if !self.facts.answers => (ThreadLiveness::Offline, self.silent_since()),
            None => (ThreadLiveness::Offline, self.missing_since(Some(thread))),
            Some(f) => {
                let liveness = thread_liveness(f);
                let since = if f.archived {
                    f.archived_since.unwrap_or(f.run_since)
                } else if liveness == ThreadLiveness::Prompt {
                    f.pending_since.unwrap_or(f.item_count_since)
                } else {
                    f.run_since
                };
                (liveness, since)
            }
        };
        ThreadRead {
            liveness,
            t3: found.and_then(|f| f.t3.clone()),
            agent: found.and_then(|f| f.agent.clone()),
            since,
            parent: found.and_then(|f| f.parent.clone()),
        }
    }
}

/// Main down, while it is (see the module doc).
fn main_down(view: &View<'_>, main: Option<&ThreadId>) -> Option<MainDown> {
    let down = |reason, since| Some(MainDown { since, reason });
    if !view.facts.answers {
        return down(MainDownReason::T3Silent, view.silent_since());
    }
    match main.and_then(|thread| view.find(thread)) {
        None => down(MainDownReason::Missing, view.missing_since(main)),
        Some(f) if f.archived => down(
            MainDownReason::Archived,
            f.archived_since.unwrap_or(f.run_since),
        ),
        Some(f) if f.run == ThreadRun::Failed => down(MainDownReason::Failed, f.run_since),
        Some(_) => None,
    }
}

/// Main's turn, when it is not down.
const fn turn(main: &ThreadFacts) -> MainTurn {
    let since = main.run_since;
    if main.run.in_turn() {
        MainTurn::InTurn { since }
    } else {
        MainTurn::Idle { since }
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

    use agent_flow_schema::socket::MissingThread;
    use agent_flow_schema::vocab::{Harness, Line};

    use super::*;

    const NOW: EpochMs = EpochMs(100_000);

    fn id(text: &str) -> ThreadId {
        ThreadId::try_from(text).unwrap()
    }

    /// A thread the reach saw at 10, in `run` since 20, its item count
    /// moved at 30.
    fn thread(name: &str, run: ThreadRun) -> ThreadFacts {
        ThreadFacts {
            thread: id(name),
            parent: None,
            project: None,
            agent: None,
            run,
            run_since: EpochMs(20),
            first_seen: EpochMs(10),
            archived: false,
            archived_since: None,
            failure: None,
            pending_runtime_request: false,
            pending_since: None,
            steps: Vec::new(),
            item_count: 3,
            item_count_since: EpochMs(30),
            last_reply: None,
            last_assistant_at: None,
            t3: None,
        }
    }

    fn facts(threads: Vec<ThreadFacts>) -> T3Facts {
        T3Facts {
            at: NOW,
            answers: true,
            silent_since: None,
            began: None,
            t3_version: None,
            threads,
            missing: Vec::new(),
            openai_lanes: 0,
            projects: Vec::new(),
        }
    }

    fn main_address(thread: &str) -> RecordAddress {
        RecordAddress {
            harness: Harness::ClaudeT3,
            thread_id: id(thread),
            claude_session_id: None,
        }
    }

    fn read(facts: &T3Facts, threads: &[ThreadId]) -> LiveRead {
        let main = main_address("t-main");
        read_liveness(&LivenessInputs {
            facts,
            main: Some(&main),
            threads,
            harness: &[],
            now: NOW,
        })
    }

    /// Every row of the spec's Liveness table. New in agent-flow (ADR 0030,
    /// 0033; spec "Liveness").
    #[test]
    fn each_thread_state_reads_its_row_of_the_table() {
        use ThreadLiveness as L;
        // (run, failure, pending request, archived) → reads as
        let table = [
            (ThreadRun::Running, None, false, false, L::InTurn),
            (ThreadRun::Starting, None, false, false, L::InTurn),
            (ThreadRun::Queued, None, false, false, L::InTurn),
            (ThreadRun::Preparing, None, false, false, L::InTurn),
            (ThreadRun::Idle, None, false, false, L::Idle),
            (ThreadRun::Completed, None, false, false, L::Idle),
            (ThreadRun::Waiting, None, false, false, L::Background),
            (ThreadRun::Running, None, true, false, L::Prompt),
            (ThreadRun::Waiting, None, true, false, L::Prompt),
            (ThreadRun::Idle, None, true, false, L::Prompt),
            (
                ThreadRun::Failed,
                Some(FailureCause::ApiError),
                false,
                false,
                L::Stalled,
            ),
            (
                ThreadRun::Failed,
                Some(FailureCause::Unreadable),
                false,
                false,
                L::Unknown,
            ),
            (ThreadRun::Failed, None, false, false, L::Unknown),
            (
                ThreadRun::Failed,
                Some(FailureCause::Other),
                false,
                false,
                L::Offline,
            ),
            (ThreadRun::Interrupted, None, false, false, L::Offline),
            (ThreadRun::Cancelled, None, false, false, L::Offline),
            (ThreadRun::Idle, None, false, true, L::Offline),
            (ThreadRun::Running, None, true, true, L::Offline),
        ];
        for (run, failure, pending, archived, expected) in table {
            let mut f = thread("t", run);
            f.failure = failure;
            f.pending_runtime_request = pending;
            f.archived = archived;
            assert_eq!(
                thread_liveness(&f),
                expected,
                "{run:?} {failure:?} {pending} {archived}"
            );
        }
    }

    /// Each thread the Records name is read: a missing one offline, since
    /// the reach's view began; a prompt since T3 raised it; any other since
    /// its run state began. Its link and agent are T3's.
    #[test]
    fn each_named_thread_is_read_with_its_since_link_and_agent() {
        let mut prompt = thread("t-lane", ThreadRun::Running);
        prompt.pending_runtime_request = true;
        prompt.t3 = Some(WebLink::try_from("http://t3.test:3773/env/t-lane").unwrap());
        let mut raised = thread("t-orch", ThreadRun::Running);
        raised.pending_runtime_request = true;
        raised.pending_since = Some(EpochMs(25));
        let mut later = thread("t-room", ThreadRun::Idle);
        later.first_seen = EpochMs(15);
        let f = facts(vec![
            thread("t-main", ThreadRun::Idle),
            prompt,
            raised,
            later,
        ]);
        let named = [id("t-lane"), id("t-orch"), id("t-room"), id("t-gone")];
        let live = read(&f, &named);
        // thread → (liveness, since, has a link): a prompt since T3 raised
        // it, or since its item count moved when T3 gave no time
        let expected = [
            ("t-lane", ThreadLiveness::Prompt, 30, true),
            ("t-orch", ThreadLiveness::Prompt, 25, false),
            ("t-room", ThreadLiveness::Idle, 20, false),
            ("t-gone", ThreadLiveness::Offline, 10, false),
        ];
        assert_eq!(live.threads.len(), 4);
        for (name, liveness, since, link) in expected {
            let r = &live.threads[&id(name)];
            assert_eq!(
                (r.liveness, r.since, r.t3.is_some()),
                (liveness, EpochMs(since), link),
                "{name}"
            );
        }
        assert_eq!(live.main.unwrap().liveness, ThreadLiveness::Idle);
    }

    /// Main down: T3 silent, main's thread missing, archived or failed (an
    /// API error included); never an idle, background, interrupted or
    /// cancelled main. Ported from matt-board's
    /// `test/seam1/30-liveness.test.ts` ("with no client at all, main reads
    /// Main down"), onto T3 thread state.
    #[test]
    fn main_is_down_while_t3_is_silent_or_its_thread_is_gone_or_failed() {
        use MainDownReason as R;
        let failed = |cause| {
            let mut f = thread("t-main", ThreadRun::Failed);
            f.failure = Some(cause);
            Some(f)
        };
        let archived = |at: Option<u64>| {
            let mut f = thread("t-main", ThreadRun::Idle);
            f.archived = true;
            f.archived_since = at.map(EpochMs);
            Some(f)
        };
        // (answers, main's thread) → Main down (reason, since)
        let table = [
            (
                false,
                Some(thread("t-main", ThreadRun::Idle)),
                Some((R::T3Silent, 70)),
            ),
            (true, None, Some((R::Missing, 10))),
            (true, archived(Some(45)), Some((R::Archived, 45))),
            // Facts that name no archive time: since its run state.
            (true, archived(None), Some((R::Archived, 20))),
            (true, failed(FailureCause::ApiError), Some((R::Failed, 20))),
            (true, failed(FailureCause::Other), Some((R::Failed, 20))),
            (
                true,
                failed(FailureCause::Unreadable),
                Some((R::Failed, 20)),
            ),
            (true, Some(thread("t-main", ThreadRun::Idle)), None),
            (true, Some(thread("t-main", ThreadRun::Waiting)), None),
            (true, Some(thread("t-main", ThreadRun::Interrupted)), None),
            (true, Some(thread("t-main", ThreadRun::Cancelled)), None),
            (true, Some(thread("t-main", ThreadRun::Running)), None),
        ];
        for (answers, main, expected) in table {
            let mut threads = vec![thread("t-other", ThreadRun::Idle)];
            threads.extend(main.clone());
            let mut f = facts(threads);
            f.answers = answers;
            f.silent_since = (!answers).then_some(EpochMs(70));
            let live = read(&f, &[]);
            let down = live.main_down.as_ref().map(|d| (d.reason, d.since.0));
            assert_eq!(down, expected, "{answers} {main:?}");
            let liveness = live.liveness.unwrap();
            assert_eq!(liveness.main_live, expected.is_none(), "{main:?}");
            assert_eq!(
                liveness.main_down_since.map(|s| s.0),
                expected.map(|e| e.1),
                "{main:?}"
            );
            assert_eq!(liveness.t3_answers, answers);
        }

        // A main thread the reach saw go: since it first saw it gone.
        let mut f = facts(vec![thread("t-other", ThreadRun::Idle)]);
        f.missing = vec![MissingThread {
            thread: id("t-main"),
            since: EpochMs(55),
        }];
        let live = read(&f, &[id("t-main")]);
        let down = live.main_down.as_ref().map(|d| (d.reason, d.since.0));
        assert_eq!(down, Some((R::Missing, 55)));
        assert_eq!(
            live.threads[&id("t-main")].since,
            EpochMs(55),
            "a missing thread reads offline since it went"
        );
    }

    /// A main the reach never saw is missing since the reach's view began:
    /// the moment it first folded T3's shell, never the facts' moment, so
    /// the next pass reads the same `since` (ticket 49). An empty shell (no
    /// thread at all, not even another effort's) included.
    #[test]
    fn a_main_the_reach_never_saw_is_missing_since_its_view_began() {
        // (threads the shell shows, the view's start) → Main down's since
        let table = [
            (vec![], Some(40), 40),
            (vec![thread("t-other", ThreadRun::Idle)], Some(5), 5),
            // Facts from before the view's start was carried: the first
            // thread the reach saw.
            (vec![thread("t-other", ThreadRun::Idle)], None, 10),
        ];
        for (threads, began, since) in table {
            for at in [NOW, EpochMs(NOW.0 + 60_000)] {
                let mut f = facts(threads.clone());
                f.at = at;
                f.began = began.map(EpochMs);
                let live = read(&f, &[id("t-main")]);
                let down = live.main_down.as_ref().map(|d| (d.reason, d.since.0));
                assert_eq!(
                    down,
                    Some((MainDownReason::Missing, since)),
                    "{threads:?} {began:?} at {at:?}"
                );
                assert_eq!(live.liveness.unwrap().main_down_since, Some(EpochMs(since)));
                assert_eq!(
                    live.threads[&id("t-main")],
                    ThreadRead {
                        liveness: ThreadLiveness::Offline,
                        t3: None,
                        agent: None,
                        since: EpochMs(since),
                        parent: None,
                    },
                    "a never-seen thread reads offline since the view began"
                );
            }
        }
    }

    /// While T3 does not answer, no thread can be read: each reads offline
    /// since T3 went silent, a prompt it last showed included.
    #[test]
    fn while_t3_is_silent_every_thread_reads_offline_since_it_went_silent() {
        let mut prompt = thread("t-lane", ThreadRun::Running);
        prompt.pending_runtime_request = true;
        let mut f = facts(vec![thread("t-main", ThreadRun::Running), prompt]);
        f.answers = false;
        f.silent_since = Some(EpochMs(70));
        let live = read(&f, &[id("t-lane"), id("t-room")]);
        for r in live.threads.values().chain(live.main.as_ref()) {
            assert_eq!(
                (r.liveness, r.since),
                (ThreadLiveness::Offline, EpochMs(70))
            );
        }
        assert_eq!(live.main_turn, Some(MainTurn::Unknown));
        assert!(!live.liveness.unwrap().linked);
    }

    /// Linked: T3 answers and shows main's thread, not archived; a failed
    /// main is linked but down.
    #[test]
    fn main_is_linked_while_t3_shows_its_thread() {
        let archived = {
            let mut f = thread("t-main", ThreadRun::Idle);
            f.archived = true;
            vec![f]
        };
        // (answers, threads) → linked
        let table = [
            (true, vec![thread("t-main", ThreadRun::Idle)], true),
            (true, vec![thread("t-main", ThreadRun::Failed)], true),
            (true, archived, false),
            (true, vec![thread("t-other", ThreadRun::Idle)], false),
            (false, vec![thread("t-main", ThreadRun::Idle)], false),
        ];
        for (answers, threads, linked) in table {
            let mut f = facts(threads.clone());
            f.answers = answers;
            assert_eq!(
                read(&f, &[]).liveness.unwrap().linked,
                linked,
                "{answers} {threads:?}"
            );
        }
    }

    /// Main's turn: in a turn or idle since its run state began, unknown
    /// while main is down.
    #[test]
    fn mains_turn_is_its_run_state_since_it_began() {
        let table = [
            (ThreadRun::Running, MainTurn::InTurn { since: EpochMs(20) }),
            (ThreadRun::Queued, MainTurn::InTurn { since: EpochMs(20) }),
            (ThreadRun::Idle, MainTurn::Idle { since: EpochMs(20) }),
            (ThreadRun::Waiting, MainTurn::Idle { since: EpochMs(20) }),
            (
                ThreadRun::Interrupted,
                MainTurn::Idle { since: EpochMs(20) },
            ),
            (ThreadRun::Failed, MainTurn::Unknown),
        ];
        for (run, expected) in table {
            let f = facts(vec![thread("t-main", run)]);
            assert_eq!(read(&f, &[]).main_turn, Some(expected), "{run:?}");
        }
    }

    /// An effort whose main has no thread: Main down, missing; no harness.
    #[test]
    fn a_main_with_no_thread_is_missing() {
        let f = facts(vec![thread("t-main", ThreadRun::Idle)]);
        let live = read_liveness(&LivenessInputs {
            facts: &f,
            main: None,
            threads: &[],
            harness: &[],
            now: NOW,
        });
        assert_eq!(
            live.main_down.map(|d| d.reason),
            Some(MainDownReason::Missing)
        );
        assert_eq!(live.main, None);
        assert_eq!(live.liveness.unwrap().harness, None);
    }

    /// Main's harness is verified when the Environment's last verification
    /// of it passed; the reach never says which version runs.
    #[test]
    fn mains_harness_is_verified_by_its_last_passing_verification() {
        let result = |harness, passed| HarnessResult {
            harness,
            at: EpochMs(5),
            harness_version: Line::try_from("2.1.5").unwrap(),
            t3_version: Line::try_from("0.1.15").unwrap(),
            passed,
            missing: Vec::new(),
        };
        // results → verified
        let table = [
            (vec![], false),
            (vec![result(Harness::ClaudeT3, false)], false),
            (vec![result(Harness::CodexT3, true)], false),
            (vec![result(Harness::ClaudeT3, true)], true),
        ];
        let f = facts(vec![thread("t-main", ThreadRun::Idle)]);
        let main = main_address("t-main");
        for (results, verified) in table {
            let live = read_liveness(&LivenessInputs {
                facts: &f,
                main: Some(&main),
                threads: &[],
                harness: &results,
                now: NOW,
            });
            assert_eq!(
                live.liveness.unwrap().harness,
                Some(HarnessCheck {
                    harness: Harness::ClaudeT3,
                    running: None,
                    verified,
                }),
                "{results:?}"
            );
        }
    }

    /// A newer T3 than the last verification passed on leaves main's
    /// harness unverified, `running` naming the T3 version the reach reads
    /// (ticket 65).
    #[test]
    fn a_t3_version_the_last_verification_did_not_pass_on_is_unverified() {
        let result = HarnessResult {
            harness: Harness::ClaudeT3,
            at: EpochMs(5),
            harness_version: Line::try_from("2.1.5").unwrap(),
            t3_version: Line::try_from("0.1.15").unwrap(),
            passed: true,
            missing: Vec::new(),
        };
        // the T3 version the reach reads → running, verified
        let table = [
            (None, None, true),
            (Some("0.1.15"), Some("T3 0.1.15"), true),
            (Some("0.1.16"), Some("T3 0.1.16"), false),
        ];
        let main = main_address("t-main");
        for (t3, running, verified) in table {
            let mut f = facts(vec![thread("t-main", ThreadRun::Idle)]);
            f.t3_version = t3.map(|v| Line::try_from(v).unwrap());
            let live = read_liveness(&LivenessInputs {
                facts: &f,
                main: Some(&main),
                threads: &[],
                harness: std::slice::from_ref(&result),
                now: NOW,
            });
            assert_eq!(
                live.liveness.unwrap().harness,
                Some(HarnessCheck {
                    harness: Harness::ClaudeT3,
                    running: running.map(|r| Line::try_from(r).unwrap()),
                    verified,
                }),
                "{t3:?}"
            );
        }
    }
}
