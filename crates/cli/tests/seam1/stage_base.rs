//! Stage base (ticket 55, moved from ticket 45; ADR 0003): a staging write
//! built on items already sent is refused. A page that has not caught up
//! with a Send (a second device, or a re-fetch that failed) still holds the
//! sent set; writing it with its edit would stage the sent items again, and
//! the next Send would carry them twice. The write's `base` (the revision it
//! replaces) tells: at or below the revision the last Send carried, it is
//! refused `stale-revision` and nothing changes. Between unsent edits the
//! last edit still wins whatever its base.
//!
//! A Send marks the staged set sent before its Send log line, then clears it
//! (`store::staged`). A clear that failed leaves the set stored at the sent
//! revision with its mark: the case writes that file in the shape the daemon
//! leaves it, since the routes cannot make the clear fail on its own (the
//! mark and the clear write one file). Sends stay queued: T3 does not answer.
//!
//! Ported from matt-board's `test/seam1/20-stage-base.test.ts`, and the
//! failed clear of `07-send.test.ts` ("a Send whose clear fails is never
//! sent twice").

use serde_json::{Value, json};

use crate::rooms::Rooms;
use crate::send::{
    items, offline_world, refused, revision, send_log, send_ok, send_refused, snap, stage_post,
    write_staged_file,
};

/// Room 04 waiting on two Cards, each with a recommendation.
fn room() -> Rooms {
    let r = offline_world();
    r.create("04", "grilling", &[]);
    r.patch(
        "04",
        &json!({ "status": "waiting", "cards": [
            { "id": "4.1", "round": 1, "title": "Where?",
              "recommendation": { "option": null, "text": "Top", "why": "First." } },
            { "id": "4.2", "round": 1, "title": "How wide?",
              "recommendation": { "option": null, "text": "300 px", "why": "Names." } },
        ] }),
    );
    r
}

/// Items deferring each of `ids`, against the Cards as the view shows them now.
fn deferring(r: &Rooms, ids: &[&str]) -> Value {
    let cards: serde_json::Map<String, Value> = ids
        .iter()
        .map(|id| {
            (
                (*id).to_owned(),
                json!({ "defer": { "snapshot": snap(r, "04", id) }, "replies": [] }),
            )
        })
        .collect();
    items(json!({ "cards": cards }))
}

/// A staging write on `base` that must land; its set.
fn stage_on(r: &Rooms, set: &Value, base: u64) -> Value {
    let answer = stage_post(r, "04", base, set);
    assert_eq!(answer.status, 200, "{answer:?}");
    answer.body["staged"].clone()
}

/// A staging write on `base` refused `stale-revision`, nothing changed; its line.
fn stale(r: &Rooms, set: &Value, base: u64) -> String {
    refused(r, || stage_post(r, "04", base, set), 409, "stale-revision")
}

/// The staged set's Card ids.
fn staged_cards(staged: &Value) -> Vec<String> {
    staged["items"]["cards"]
        .as_object()
        .map(|cards| cards.keys().cloned().collect())
        .unwrap_or_default()
}

#[test]
fn between_unsent_edits_the_last_edit_wins_whatever_its_base() {
    // from test/seam1/20-stage-base.test.ts ("between unsent edits the last edit wins whatever its base")
    let r = room();
    assert_eq!(stage_on(&r, &deferring(&r, &["4.1"]), 0)["revision"], 1);
    assert_eq!(stage_on(&r, &deferring(&r, &["4.2"]), 1)["revision"], 2);
    // An edit from a page still at revision 0 (no Send in between) replaces the set.
    let third = stage_on(&r, &deferring(&r, &["4.1"]), 0);
    assert_eq!(third["revision"], 3);
    assert_eq!(staged_cards(&third), ["4.1"]);
}

#[test]
fn a_write_at_or_below_the_sent_revision_is_refused_and_one_above_it_is_taken() {
    // from test/seam1/20-stage-base.test.ts ("a write at the sent revision R is
    // refused with stale-revision and the log is unchanged; at R+1 it is accepted")
    let r = room();
    stage_on(&r, &deferring(&r, &["4.1"]), 0);
    let sent_at = revision(&r.view("04"));
    assert_eq!(send_ok(&r, "04")["n"], 1);
    let log = send_log(&r, "04");
    let cleared = r.view("04")["staged"].clone();
    assert_eq!(
        cleared,
        json!({ "revision": sent_at + 1, "items": { "cards": {}, "proto": [], "wrap": null } })
    );

    // The page that sent (or another that never caught up) writes the sent set plus an edit, at R.
    let line = stale(&r, &deferring(&r, &["4.1", "4.2"]), sent_at);
    assert_eq!(
        line,
        format!(
            "the staged items at revision {sent_at} went out as Send #1: reload the room and stage again"
        )
    );
    stale(&r, &deferring(&r, &["4.2"]), sent_at - 1);
    assert_eq!(send_log(&r, "04"), log);
    assert_eq!(r.view("04")["staged"], cleared);

    // A page that saw the cleared set (R+1) stages again, and its set Sends as #2.
    let next = stage_on(&r, &deferring(&r, &["4.2"]), sent_at + 1);
    assert_eq!(next["revision"], sent_at + 2);
    assert_eq!(staged_cards(&next), ["4.2"]);
    assert_eq!(send_log(&r, "04"), log);
}

#[test]
fn after_a_send_whose_clear_failed_the_set_reads_as_sent_and_is_never_sent_twice() {
    // from test/seam1/20-stage-base.test.ts ("after a Send whose clear failed:
    // the view's revision (nothing staged at the sent revision) still takes a
    // write; anything older is refused") and test/seam1/07-send.test.ts ("a
    // thread reply and Prototype feedback logged as Send N, with the clear
    // failing, cannot become Send N+1")
    let r = room();
    stage_on(&r, &deferring(&r, &["4.1"]), 0);
    assert_eq!(send_ok(&r, "04")["n"], 1);
    r.patch("04", &json!({ "handled": 1 }));
    let s = snap(&r, "04", "4.2");
    let set = items(
        json!({ "cards": { "4.2": { "replies": [{ "text": "Why not both?", "snapshot": s }] } } }),
    );
    let staged = stage_on(&r, &set, revision(&r.view("04")));
    let sent_at = staged["revision"].as_u64().expect("a revision");
    assert_eq!(send_ok(&r, "04")["n"], 2);
    assert_eq!(
        send_log(&r, "04")[1]["actions"],
        json!([{ "kind": "thread", "card": "4.2", "text": "Why not both?" }])
    );
    // The file as a Send leaves it when its clear fails: the set it sent, at
    // the revision it carried, marked sent.
    write_staged_file(
        &r,
        "04",
        &json!({ "revision": sent_at, "items": staged["items"], "sent": { "n": 2, "revision": sent_at } }),
    );

    // Read as sent: nothing staged, at the same revision.
    let view = r.view("04");
    assert_eq!(
        view["staged"],
        json!({ "revision": sent_at, "items": { "cards": {}, "proto": [], "wrap": null } })
    );
    assert_eq!(view["changed"], json!([]));
    r.patch("04", &json!({ "handled": 2 }));
    assert_eq!(r.view("04")["sends"]["open"], true);
    send_refused(&r, "04", "send-gate", "nothing is staged", (None, None));
    send_refused(
        &r,
        "04",
        "send-gate",
        "nothing is staged",
        (None, Some(sent_at)),
    );
    assert_eq!(send_log(&r, "04").len(), 2);

    // Anything older than the view's revision is refused; the view's own is taken.
    stale(&r, &deferring(&r, &["4.2"]), sent_at - 1);
    let next = stage_on(&r, &deferring(&r, &["4.1"]), sent_at);
    assert_eq!(next["revision"], sent_at + 1);
    assert_eq!(staged_cards(&next), ["4.1"]);
    assert_eq!(send_ok(&r, "04")["n"], 3);
    assert_eq!(
        send_log(&r, "04")[2]["actions"],
        json!([{ "kind": "defer", "card": "4.1" }])
    );
}

#[test]
fn a_mark_whose_send_never_landed_is_no_mark() {
    // New in agent-flow: a Send marks the set before its log line; when the
    // line does not land, the set still stands and goes as that number.
    let r = room();
    let staged = stage_on(&r, &deferring(&r, &["4.1"]), 0);
    write_staged_file(
        &r,
        "04",
        &json!({ "revision": 1, "items": staged["items"], "sent": { "n": 1, "revision": 1 } }),
    );
    assert_eq!(r.view("04")["staged"], staged);
    assert_eq!(send_ok(&r, "04")["n"], 1);
    assert_eq!(
        send_log(&r, "04")[0]["actions"],
        json!([{ "kind": "defer", "card": "4.1" }])
    );
}
