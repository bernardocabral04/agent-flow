//! Accepting a Resolution card, on the room's side (ticket 46; ADR 0003): a
//! Resolution card needs no recommendation, so it folds and is served
//! without one; a Send accepting it reaches the room through `room pending`
//! like any answer; and the room's resolving write closes it, after which
//! nothing is pending.
//!
//! Ported from matt-board's `test/seam1/24-resolution-accept.test.ts`, the
//! half the room's seams reach: the Send is logged as the daemon logs it, and
//! what the room reads and writes is asserted. Moved to ticket 55's
//! `send.rs`, since they stage and Send through the `staged` and `send`
//! routes: "an accept on an ordinary Card without a recommendation is still
//! refused as invalid, and nothing changes", and the staging and Sending
//! half of "an accept on a Resolution card without a recommendation is
//! staged and Sent".

use serde_json::{Value, json};

use crate::rooms::{Rooms, card, iso, send_line};
use crate::support::clock::T0;

/// Room 04 waiting on an ordinary Card and a Resolution card proposing
/// terms only, neither with a recommendation.
fn proposing() -> Rooms {
    let r = Rooms::new();
    r.create("04", "grilling", &[]);
    r.patch(
        "04",
        &json!({ "status": "waiting", "cards": [
            { "id": "4.1", "round": 1, "title": "How long do journals keep history?" },
            { "id": "R", "round": 2, "title": "The room proposes to resolve", "resolution": {
                "decision": "Journals keep thirty days.",
                "adr": { "kind": "terms-only" }, "terms": ["Journal"], "assumptions": [],
            } },
        ] }),
    );
    r
}

#[test]
fn a_resolution_card_without_a_recommendation_folds_and_is_served() {
    // from test/seam1/24-resolution-accept.test.ts ("an accept on a Resolution
    // card without a recommendation is staged and Sent": the Card it accepts)
    let r = proposing();
    let view = r.view("04");
    let resolution = card(&view, "R");
    assert_eq!(resolution["recommendation"], Value::Null);
    assert_eq!(
        resolution["resolution"],
        json!({ "decision": "Journals keep thirty days.", "adr": { "kind": "terms-only" },
                "terms": ["Journal"], "assumptions": [] })
    );
    assert_eq!(card(&view, "4.1")["recommendation"], Value::Null);
}

#[test]
fn an_accepted_resolution_card_is_pending_until_the_room_resolves() {
    // from test/seam1/24-resolution-accept.test.ts ("… is staged and Sent":
    // the Send's one action, `{ kind: answer, card: R, answer: accept }`)
    let r = proposing();
    let at = T0 + 5_000;
    r.log_sends(
        "04",
        &[send_line(
            1,
            at,
            "04",
            json!([{ "kind": "answer", "card": "R", "answer": { "kind": "accept" } }]),
        )],
    );
    assert_eq!(
        r.pending("04"),
        [
            format!(
                "SEND 1 · from Bernardo on the Board · created by agent-flow · 1 action · {}",
                iso(at)
            ),
            "R · answer: resolution accepted".to_owned(),
        ]
    );

    // The room applies it: it resolves, terms only, and marks Send 1 handled.
    r.patch(
        "04",
        &json!({ "status": "resolved", "handled": 1, "resolution": { "kind": "terms-only" },
                 "cards": [{ "id": "R", "status": "answered", "answer": {
                     "choice": { "kind": "accept" }, "via": { "kind": "send", "n": 1 } } }] }),
    );
    assert_eq!(r.pending("04"), ["no Sends above handled 1"]);
    let view = r.view("04");
    assert_eq!(view["record"]["status"], "resolved");
    assert_eq!(
        view["record"]["resolution"],
        json!({ "kind": "terms-only" })
    );
    assert_eq!(
        card(&view, "R")["answer"],
        json!({ "choice": { "kind": "accept" }, "via": { "kind": "send", "n": 1 } })
    );
}
