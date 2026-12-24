//! Home (ADR 0028; spec "What it computes that is new"): one Environment's
//! efforts in the compiler's order (the effort with the longest-waiting item
//! first, then other efforts that need Bernardo, then working, then
//! finished), and the Settled shelf (home's `settled` list). Legacy, settled
//! and abandoned efforts arrive up front as model flags (`EffortFlags`, which
//! `crate::compile` derives from the Sources store reads), so no later ticket
//! edits this signature: they appear only on the Settled shelf.
//!
//! - **The cards.** Every effort not put away, in three bands ([`Band`]):
//!   those whose Requires-attention set is not empty, by their
//!   longest-waiting item (oldest `since` first), so the effort with the
//!   longest-waiting item leads and the others that need him follow; then
//!   the working ones, the most recently written first; then the Finished
//!   ones, the most recently merged first. Each card carries the effort's
//!   own items, longest waiting first.
//! - **The Environment's items** ([`environment_attention`]). Every card's
//!   items, longest waiting first across every effort; items that began at
//!   the same moment keep the cards' order. A put-away effort's items are not
//!   in it, so the cards and the "you are here" strip count the same items.
//!   Home does not serve it (ticket 22): only the `room` route's strip reads
//!   it, for its count and its jump.
//! - **The Settled shelf.** Every effort settled, abandoned or Legacy, the most
//!   recently put away first (a Legacy effort was put away by the Cutover and
//!   carries no time: it sorts after, the most recently written first).
//! - **Broken efforts**, by id.
//!
//! Ported from matt-board's `server/src/compiler/home.ts`, reordered by
//! ADR 0028 (efforts first, by what has waited longest).

use std::cmp::Reverse;

use agent_flow_schema::model::{
    AttentionItem, BrokenEffort, EffortCard, EffortModel, EffortPreview, Home, ModelNode,
    NodePhase, PreviewNode, SettledEffort,
};
use agent_flow_schema::vocab::{EnvironmentId, EpochMs, Writer};

use crate::eta::{EtaModel, main_down_since};
use crate::graph::roll_up;

/// What home is compiled from.
#[derive(Debug, Clone, Copy)]
pub struct HomeInputs<'a> {
    /// The daemon's clock.
    pub now: EpochMs,
    /// This Environment.
    pub environment: &'a EnvironmentId,
    /// Every effort of the Environment, as home reads it ([`effort_row`]),
    /// settled and abandoned ones included.
    pub efforts: &'a [EffortRow],
    /// Each Legacy effort's Settled row, as store keeps it ([`legacy_row`]):
    /// a Legacy effort is only ever on the Settled shelf, so store keeps its
    /// row and never its model (RS-9).
    pub legacy: &'a [LegacyRow],
    /// Efforts that cannot be compiled.
    pub broken: &'a [BrokenEffort],
    /// This device's Sidebar fold.
    pub sidebar_folded: bool,
}

/// A Legacy effort's Settled row with what orders it on the shelf: all home
/// reads of a Legacy effort, a few hundred bytes a node where its model
/// holds kilobytes (RS-9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyRow {
    /// The row.
    pub row: SettledEffort,
    /// When it was put away; `None` when the Cutover did.
    pub put_away_at: Option<EpochMs>,
    /// Its last write, or when it was opened.
    pub last_write_at: EpochMs,
}

/// All home reads of one effort's live model: a few kilobytes where the
/// model of an effort of real weight holds hundreds, so a caller keeps it
/// between two home reads (RS-9).
#[derive(Debug, Clone, PartialEq)]
pub enum EffortRow {
    /// An effort not put away: its card.
    Shown(Box<ShownEffort>),
    /// One on the Settled shelf: its row there.
    PutAway(Box<LegacyRow>),
}

/// An effort's card, with what its ETA reads beside it.
#[derive(Debug, Clone, PartialEq)]
pub struct ShownEffort {
    /// The card, carrying the ETA its model had.
    pub card: EffortCard,
    /// Since when main is down.
    pub main_down_since: Option<EpochMs>,
}

impl ShownEffort {
    /// What the effort's ETA reads of its model.
    pub fn eta_model(&self) -> EtaModel<'_> {
        EtaModel {
            finished: self.card.finished.is_some(),
            attention: &self.card.waiting,
            main_down_since: self.main_down_since,
        }
    }
}

/// What home reads of the effort compiled live as `model`, in
/// `environment` when the effort names none. Pure.
pub fn effort_row(model: &EffortModel, environment: &EnvironmentId) -> EffortRow {
    if is_put_away(model) {
        return EffortRow::PutAway(Box::new(legacy_row(model)));
    }
    EffortRow::Shown(Box::new(ShownEffort {
        card: effort_card(model, environment),
        main_down_since: main_down_since(model),
    }))
}

/// The Settled row of the Legacy effort compiled as `model`. Pure.
pub fn legacy_row(model: &EffortModel) -> LegacyRow {
    LegacyRow {
        row: settled_row(model),
        put_away_at: put_away_at(model),
        last_write_at: last_write_at(model),
    }
}

/// The efforts not put away, in the cards' order, and the put-away ones.
fn split_in_card_order(efforts: &[EffortRow]) -> (Vec<&EffortCard>, Vec<&LegacyRow>) {
    let mut shown: Vec<&EffortCard> = Vec::new();
    let mut put_away: Vec<&LegacyRow> = Vec::new();
    for effort in efforts {
        match effort {
            EffortRow::Shown(shown_effort) => shown.push(&shown_effort.card),
            EffortRow::PutAway(row) => put_away.push(row),
        }
    }
    shown.sort_by_cached_key(|c| (card_band(c), Reverse(c.last_write_at), c.effort.clone()));
    (shown, put_away)
}

/// Every item that waits on Bernardo in this Environment, longest waiting
/// first, a tie in the cards' order; a put-away effort's items are not in it.
/// Pure.
pub fn environment_attention(efforts: &[EffortRow]) -> Vec<AttentionItem> {
    let (shown, _) = split_in_card_order(efforts);
    let mut items: Vec<AttentionItem> = shown.iter().flat_map(|c| c.waiting.clone()).collect();
    items.sort_by_key(|i| i.since);
    items
}

/// Home, in the compiler's order. Pure.
pub fn home(inputs: &HomeInputs<'_>) -> Home {
    let (shown, put_away) = split_in_card_order(inputs.efforts);
    let efforts: Vec<EffortCard> = shown.into_iter().cloned().collect();

    let mut put_away: Vec<LegacyRow> = put_away.into_iter().chain(inputs.legacy).cloned().collect();
    put_away.sort_by_cached_key(|r| {
        (
            Reverse(r.put_away_at),
            Reverse(r.last_write_at),
            r.row.effort.clone(),
        )
    });
    let settled = put_away.into_iter().map(|r| r.row).collect();

    let mut broken = inputs.broken.to_vec();
    broken.sort_by(|a, b| a.effort.cmp(&b.effort));

    Home {
        now: inputs.now,
        environment: inputs.environment.clone(),
        efforts,
        broken,
        settled,
        sidebar_folded: inputs.sidebar_folded,
    }
}

/// On the Settled shelf: settled, abandoned, or Legacy.
fn is_put_away(model: &EffortModel) -> bool {
    let flags = &model.flags;
    flags.legacy || flags.settled.is_some() || flags.abandoned.is_some()
}

/// When it was put away, the later of its settle and its abandon; `None`
/// for a Legacy effort, put away by the Cutover.
fn put_away_at(model: &EffortModel) -> Option<EpochMs> {
    let flags = &model.flags;
    let settled = flags.settled.as_ref().map(|a| a.at);
    let abandoned = flags.abandoned.as_ref().and_then(|a| a.at);
    settled.max(abandoned)
}

/// A card's band, in home's order: an effort that needs Bernardo, by its
/// longest-waiting item; then working; then Finished, the newest merge
/// first. Ties fall to the most recently written, then the id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Band {
    /// Since when its oldest item has waited.
    Needs(EpochMs),
    /// Neither waiting nor Finished.
    Working,
    /// When it merged, newest first.
    Finished(Reverse<EpochMs>),
}

/// The effort's [`Band`].
fn card_band(card: &EffortCard) -> Band {
    if let Some(oldest) = card.waiting.iter().map(|i| i.since).min() {
        Band::Needs(oldest)
    } else if let Some(finished) = &card.finished {
        Band::Finished(Reverse(finished.at))
    } else {
        Band::Working
    }
}

/// The effort's last write, or when it was opened.
fn last_write_at(model: &EffortModel) -> EpochMs {
    model.moments.last().map_or(model.range.start, |m| m.at)
}

/// The graph in miniature, in the same Swimlanes.
fn preview(model: &EffortModel) -> EffortPreview {
    EffortPreview {
        lanes: model.lanes.iter().map(|l| l.key.clone()).collect(),
        nodes: model
            .nodes
            .iter()
            .map(|n| {
                let base = n.base();
                PreviewNode {
                    id: n.id(),
                    lane: base.lane.clone(),
                    depth: base.depth,
                    phase: base.phase,
                }
            })
            .collect(),
        edges: model.edges.clone(),
    }
}

/// The state dot: waiting while anything requires attention, done when
/// Finished, else the tickets' and the spec's rolled-up phase (ghosts left
/// out), else main's.
fn dot(model: &EffortModel) -> NodePhase {
    if !model.attention.is_empty() {
        return NodePhase::Waiting;
    }
    if model.flags.finished.is_some() {
        return NodePhase::Done;
    }
    let phases: Vec<Option<NodePhase>> = model
        .nodes
        .iter()
        .filter(|n| matches!(n, ModelNode::Ticket(_) | ModelNode::Spec(_)))
        .map(|n| (!n.base().ghost).then_some(n.base().phase))
        .collect();
    roll_up(&phases, false)
        .or_else(|| model.nodes.first().map(|n| n.base().phase))
        .unwrap_or(NodePhase::Working)
}

/// An effort's card on home.
fn effort_card(model: &EffortModel, environment: &EnvironmentId) -> EffortCard {
    EffortCard {
        effort: model.effort.clone(),
        environment: model
            .environment
            .clone()
            .unwrap_or_else(|| environment.clone()),
        name: model.name.clone(),
        project: model.project.clone(),
        subtitle: model.subtitle.clone(),
        phase: model.phase,
        dot: dot(model),
        waiting: model.attention.clone(),
        main_live: model.liveness.as_ref().is_none_or(|l| l.main_live),
        eta: model.eta.clone(),
        next: model
            .next
            .as_ref()
            .and_then(|n| n.iter().find(|l| l.writer == Writer::main()).cloned()),
        preview: preview(model),
        sub_sessions: model.sub_sessions.clone(),
        finished: model.flags.finished.clone(),
        opened_at: model.range.start,
        last_write_at: last_write_at(model),
    }
}

/// An effort's row on the Settled shelf.
fn settled_row(model: &EffortModel) -> SettledEffort {
    SettledEffort {
        effort: model.effort.clone(),
        environment: model.environment.clone(),
        name: model.name.clone(),
        project: model.project.clone(),
        subtitle: model.subtitle.clone(),
        flags: model.flags.clone(),
        preview: preview(model),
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

    use std::collections::BTreeMap;

    use agent_flow_schema::model::{
        Abandoned, ActWhere, AttentionSubject, EffortMoment, EffortPhase, Finished, Liveness,
        Settled,
    };
    use agent_flow_schema::status_record::StatusWrite;
    use agent_flow_schema::vocab::{AskKind, AskNumber, EffortId, HttpsUrl, Line};
    use serde_json::json;

    use super::*;
    use crate::compile::{
        DeviceDisplay, Entry, Moment, PrFact, SettledFact, Sources, StatusSource, compile,
    };

    /// A live model of a bare effort `id`, opened at 1.
    fn model(id: &str) -> EffortModel {
        let write: StatusWrite = serde_json::from_value(json!({
            "v": 2, "at": 1, "effort": id, "writer": "main", "op": {
                "verb": "open", "repoRoot": format!("/home/b/{id}"),
                "scratchDir": format!("/home/b/{id}/.scratch/e"), "environment": "box",
                "main": { "harness": "claude-t3", "threadId": format!("t-main-{id}") }
            }
        }))
        .unwrap();
        let sources = Sources {
            effort: EffortId::try_from(id).unwrap(),
            main: StatusSource {
                writer: Writer::main(),
                journal: vec![Entry::read(1, write)],
            },
            orchs: Vec::new(),
            rooms: Vec::new(),
            asks: Vec::new(),
            pr: PrFact::default(),
            settled: SettledFact::default(),
            display: DeviceDisplay::default(),
            watch: None,
            harness: Vec::new(),
            secret_paths: BTreeMap::new(),
        };
        compile(&sources, None, Moment::Live { now: EpochMs(100) }).unwrap()
    }

    /// An ask item of effort `id`, waiting since `since`.
    fn waiting(id: &str, n: u32, since: u64) -> AttentionItem {
        AttentionItem {
            id: format!("{id}/ask/{n}"),
            effort: EffortId::try_from(id).unwrap(),
            effort_title: id.to_owned(),
            since: EpochMs(since),
            act_where: ActWhere::Board,
            subject: AttentionSubject::Ask {
                ask: AskNumber::try_from(n).unwrap(),
                ask_kind: AskKind::Fyi,
                ticket: None,
                title: None,
            },
        }
    }

    /// What an effort is, for a row.
    enum Kind {
        /// Items waiting since these moments.
        Needs(&'static [u64]),
        /// Working.
        Working,
        /// Finished at this moment.
        Finished(u64),
        /// Settled (a Finished one) at this moment.
        Settled(u64),
        /// Abandoned at this moment, with an alarm item that is not counted.
        Abandoned(u64),
        /// Legacy, put away by the Cutover.
        Legacy,
    }

    /// Effort `id`, last written at `last`, as `kind`.
    fn effort(id: &str, last: u64, kind: &Kind) -> EffortModel {
        let mut m = model(id);
        m.moments = vec![EffortMoment {
            at: EpochMs(last),
            writer: None,
            phase: EffortPhase::Build,
        }];
        let finished = |at: u64| Finished {
            at: EpochMs(at),
            url: HttpsUrl::try_from("https://github.com/o/r/pull/7").unwrap(),
        };
        match kind {
            Kind::Needs(since) => {
                m.attention = since
                    .iter()
                    .enumerate()
                    .map(|(i, s)| waiting(id, u32::try_from(i).unwrap() + 1, *s))
                    .collect();
            }
            Kind::Working => {}
            Kind::Finished(at) => m.flags.finished = Some(finished(*at)),
            Kind::Settled(at) => {
                m.flags.finished = Some(finished(*at - 1));
                m.flags.settled = Some(Settled { at: EpochMs(*at) });
            }
            Kind::Abandoned(at) => {
                m.flags.abandoned = Some(Abandoned {
                    at: Some(EpochMs(*at)),
                    main_down_since: Some(EpochMs(2)),
                });
                m.attention = vec![waiting(id, 1, 1)];
            }
            Kind::Legacy => {
                m.flags.legacy = true;
                m.flags.abandoned = Some(Abandoned {
                    at: None,
                    main_down_since: None,
                });
                m.environment = None;
            }
        }
        m
    }

    /// What home reads of each of `efforts`.
    fn rows_of(efforts: &[EffortModel]) -> Vec<EffortRow> {
        let environment = EnvironmentId::try_from("box").unwrap();
        efforts
            .iter()
            .map(|m| effort_row(m, &environment))
            .collect()
    }

    fn compiled(efforts: &[EffortModel], broken: &[BrokenEffort]) -> Home {
        home(&HomeInputs {
            now: EpochMs(100),
            environment: &EnvironmentId::try_from("box").unwrap(),
            efforts: &rows_of(efforts),
            legacy: &[],
            broken,
            sidebar_folded: true,
        })
    }

    /// One row's efforts: (id, last write, what it is).
    type Efforts = Vec<(&'static str, u64, Kind)>;

    /// A Legacy effort handed in as its kept row ([`legacy_row`]) gives the
    /// home its model gives: the same shelf in the same order, among
    /// settled and abandoned efforts and other Legacy ones, and no card.
    #[test]
    fn a_legacy_efforts_kept_row_gives_the_home_its_model_gives() {
        let efforts: Efforts = vec![
            ("working-2026-12-12", 90, Kind::Working),
            ("legacy-old-2026-10-01", 20, Kind::Legacy),
            ("settled-2026-12-12", 60, Kind::Settled(70)),
            ("legacy-new-2026-10-02", 40, Kind::Legacy),
            ("abandoned-2026-12-12", 50, Kind::Abandoned(80)),
        ];
        let models: Vec<EffortModel> = efforts
            .iter()
            .map(|(id, last, kind)| effort(id, *last, kind))
            .collect();
        let (legacy, ours): (Vec<EffortModel>, Vec<EffortModel>) =
            models.iter().cloned().partition(|m| m.flags.legacy);
        let rows: Vec<LegacyRow> = legacy.iter().map(legacy_row).collect();
        let environment = EnvironmentId::try_from("box").unwrap();
        let with_rows = home(&HomeInputs {
            now: EpochMs(100),
            environment: &environment,
            efforts: &rows_of(&ours),
            legacy: &rows,
            broken: &[],
            sidebar_folded: true,
        });
        assert_eq!(with_rows, compiled(&models, &[]));
        let shelf: Vec<&str> = with_rows
            .settled
            .iter()
            .map(|r| r.effort.as_str())
            .collect();
        assert_eq!(
            shelf,
            [
                "abandoned-2026-12-12",
                "settled-2026-12-12",
                "legacy-new-2026-10-02",
                "legacy-old-2026-10-01"
            ]
        );
        assert_eq!(
            environment_attention(&rows_of(&ours)),
            environment_attention(&rows_of(&models))
        );
    }

    /// Home's order: the effort with the longest-waiting item first, then
    /// the other efforts that need Bernardo, then working (most recently
    /// written first), then finished (most recently merged first); a Legacy,
    /// a settled and an abandoned effort only on the Settled shelf, the most
    /// recently put away first and Legacy last, without its Environment;
    /// the Environment's items are every card's, longest waiting first, a tie
    /// in card order, none from the Settled shelf. Ported from matt-board's
    /// test/seam1/09-attention.test.ts ("home … carry the same set at the
    /// same moment"), reordered by ADR 0028.
    #[test]
    fn home_orders_the_efforts_and_the_environments_items() {
        // (row, efforts) → (cards, Settled with its Environment, the
        // Environment's items)
        type Expected = (
            Vec<&'static str>,
            Vec<(&'static str, Option<&'static str>)>,
            Vec<(&'static str, u64)>,
        );
        let table: Vec<(&str, Efforts, Expected)> = vec![
            (
                "the longest-waiting item first; a tie in the Environment's items in card order",
                vec![
                    ("needs-late-2026-12-12", 50, Kind::Needs(&[7, 5])),
                    ("working-2026-12-12", 90, Kind::Working),
                    ("needs-first-2026-12-12", 10, Kind::Needs(&[3, 7])),
                ],
                (
                    vec![
                        "needs-first-2026-12-12",
                        "needs-late-2026-12-12",
                        "working-2026-12-12",
                    ],
                    vec![],
                    vec![
                        ("needs-first-2026-12-12/ask/1", 3),
                        ("needs-late-2026-12-12/ask/2", 5),
                        ("needs-first-2026-12-12/ask/2", 7),
                        ("needs-late-2026-12-12/ask/1", 7),
                    ],
                ),
            ),
            (
                "working by last write, then Finished by newest merge",
                vec![
                    ("finished-old-2026-12-12", 60, Kind::Finished(40)),
                    ("working-old-2026-12-12", 20, Kind::Working),
                    ("finished-new-2026-12-12", 45, Kind::Finished(50)),
                    ("working-new-2026-12-12", 30, Kind::Working),
                ],
                (
                    vec![
                        "working-new-2026-12-12",
                        "working-old-2026-12-12",
                        "finished-new-2026-12-12",
                        "finished-old-2026-12-12",
                    ],
                    vec![],
                    vec![],
                ),
            ),
            (
                "Legacy, settled and abandoned only on the Settled shelf, their items not in the Environment's",
                vec![
                    ("legacy-2025-01-01", 90, Kind::Legacy),
                    ("settled-2026-12-12", 70, Kind::Settled(60)),
                    ("working-2026-12-12", 20, Kind::Working),
                    ("abandoned-2026-12-12", 10, Kind::Abandoned(70)),
                ],
                (
                    vec!["working-2026-12-12"],
                    vec![
                        ("abandoned-2026-12-12", Some("box")),
                        ("settled-2026-12-12", Some("box")),
                        ("legacy-2025-01-01", None),
                    ],
                    vec![],
                ),
            ),
            ("no effort", vec![], (vec![], vec![], vec![])),
        ];
        // The same, owned, as got.
        type Owned = (
            Vec<String>,
            Vec<(String, Option<String>)>,
            Vec<(String, u64)>,
        );
        for (row, rows, (cards, settled, next)) in table {
            let efforts: Vec<EffortModel> = rows
                .iter()
                .map(|(id, last, k)| effort(id, *last, k))
                .collect();
            let h = compiled(&efforts, &[]);
            let got: Owned = (
                h.efforts
                    .iter()
                    .map(|c| c.effort.as_str().to_owned())
                    .collect(),
                h.settled
                    .iter()
                    .map(|a| {
                        (
                            a.effort.as_str().to_owned(),
                            a.environment.as_ref().map(|e| e.as_str().to_owned()),
                        )
                    })
                    .collect(),
                environment_attention(&rows_of(&efforts))
                    .iter()
                    .map(|i| (i.id.clone(), i.since.0))
                    .collect(),
            );
            let expected: Owned = (
                cards.into_iter().map(str::to_owned).collect(),
                settled
                    .into_iter()
                    .map(|(id, env)| (id.to_owned(), env.map(str::to_owned)))
                    .collect(),
                next.into_iter()
                    .map(|(id, since)| (id.to_owned(), since))
                    .collect(),
            );
            assert_eq!(got, expected, "{row}");
            assert!(h.sidebar_folded, "{row}");
            assert_eq!(h.environment.as_str(), "box", "{row}");
        }
    }

    /// Broken efforts are listed by id.
    #[test]
    fn broken_efforts_are_listed_by_id() {
        let broken = |id: &str| BrokenEffort {
            effort: EffortId::try_from(id).unwrap(),
            error: Line::try_from("no open line").unwrap(),
            since: None,
        };
        let table: Vec<(&str, Vec<&str>, Vec<&str>)> = vec![
            ("none", vec![], vec![]),
            (
                "out of order",
                vec!["zz-2026-12-12", "aa-2026-12-12", "mm-2026-12-12"],
                vec!["aa-2026-12-12", "mm-2026-12-12", "zz-2026-12-12"],
            ),
        ];
        for (row, input, expected) in table {
            let input: Vec<BrokenEffort> = input.into_iter().map(broken).collect();
            let got: Vec<String> = compiled(&[], &input)
                .broken
                .iter()
                .map(|b| b.effort.as_str().to_owned())
                .collect();
            assert_eq!(got, expected, "{row}");
        }
    }

    /// Main down, as liveness says it.
    fn main_down(m: &mut EffortModel) {
        m.liveness = Some(Liveness {
            t3_answers: false,
            linked: false,
            main_live: false,
            main_down_since: Some(EpochMs(20)),
            harness: None,
        });
    }

    /// A model with no Environment of its own.
    fn no_environment(m: &mut EffortModel) {
        m.environment = None;
    }

    /// Leaves the model as it is.
    fn as_is(_: &mut EffortModel) {}

    /// A card carries its own items longest waiting first, the state dot
    /// (waiting while anything needs him, done when Finished, else rolled up:
    /// a bare effort's spec is next), whether main is live, its Environment
    /// (this one when the model names none), and its first and last writes;
    /// its phase, Sub-session count and preview are the model's.
    #[test]
    fn a_card_carries_its_items_and_state() {
        // (dot, main live, items, Environment, opened, last write)
        type Card = (NodePhase, bool, Vec<String>, String, u64, u64);
        // What a row does to the model before home reads it.
        type Tweak = fn(&mut EffortModel);
        let table: Vec<(&str, Kind, Tweak, Card)> = vec![
            (
                "an effort that needs him",
                Kind::Needs(&[9, 4]),
                as_is,
                (
                    NodePhase::Waiting,
                    true,
                    vec![
                        "e-2026-12-12/ask/2".to_owned(),
                        "e-2026-12-12/ask/1".to_owned(),
                    ],
                    "box".to_owned(),
                    1,
                    40,
                ),
            ),
            (
                "a bare working effort",
                Kind::Working,
                as_is,
                (NodePhase::Next, true, vec![], "box".to_owned(), 1, 40),
            ),
            (
                "main down",
                Kind::Working,
                main_down,
                (NodePhase::Next, false, vec![], "box".to_owned(), 1, 40),
            ),
            (
                "Finished",
                Kind::Finished(35),
                as_is,
                (NodePhase::Done, true, vec![], "box".to_owned(), 1, 40),
            ),
            (
                "no Environment on the model: this one",
                Kind::Working,
                no_environment,
                (NodePhase::Next, true, vec![], "box".to_owned(), 1, 40),
            ),
        ];
        for (row, kind, tweak, expected) in table {
            let mut m = effort("e-2026-12-12", 40, &kind);
            // Items longest waiting first, as the compile gives them.
            m.attention.sort_by_key(|i| i.since);
            tweak(&mut m);
            let h = compiled(std::slice::from_ref(&m), &[]);
            let card = &h.efforts[0];
            let got: Card = (
                card.dot,
                card.main_live,
                card.waiting.iter().map(|i| i.id.clone()).collect(),
                card.environment.as_str().to_owned(),
                card.opened_at.0,
                card.last_write_at.0,
            );
            assert_eq!(got, expected, "{row}");
            assert_eq!(card.waiting, m.attention, "{row}");
            assert_eq!(card.phase, m.phase, "{row}");
            assert_eq!(card.sub_sessions, m.sub_sessions, "{row}");
            assert_eq!(card.preview.nodes.len(), m.nodes.len(), "{row}");
        }
    }
}
