//! A room's type through the binary (ticket 46; ADR 0013): `room create
//! --type` records what the room decides, domain, technical or experience,
//! beside its kind; the `room` route and the effort graph's room summary
//! carry it. A re-launch's create keeps it, sets it once on a room created
//! without one, and never changes it; an unknown type is a usage error
//! (VRB-4: clap's one line, exit 2).
//!
//! Ported from matt-board's `test/seam1/38-room-types.test.ts`. Its
//! Requires-attention half is the attention area's (ticket 47).

use serde_json::{Value, json};

use crate::rooms::{Rooms, summary};
use crate::status_record::node;

/// The room's type, as the `room` route serves its Record.
fn room_type(r: &Rooms, room: &str) -> Value {
    r.view(room)["record"]["type"].clone()
}

#[test]
fn create_with_a_type_records_it_and_the_room_and_the_graph_carry_it() {
    // from test/seam1/38-room-types.test.ts ("room create --type records it,
    // and the room view, the graph and Requires attention carry it")
    let r = Rooms::new();
    r.create("04", "grilling", &["--type", "experience"]);
    r.patch(
        "04",
        &json!({ "status": "waiting", "cards": [{ "id": "1.1", "round": 1, "title": "Which?" }] }),
    );
    assert_eq!(room_type(&r, "04"), "experience");
    let model = r.model(None);
    assert_eq!(summary(&model, "04")["type"], "experience");
    assert_eq!(node(&model, "decision:04")["room"]["type"], "experience");
}

#[test]
fn a_room_created_without_a_type_has_none_and_a_relaunch_may_set_it_once() {
    // from test/seam1/38-room-types.test.ts ("a room created without a type
    // has none, and a re-spawn's create may set it once")
    let r = Rooms::new();
    r.create("05", "grilling", &[]);
    assert_eq!(room_type(&r, "05"), Value::Null);
    r.create("05", "grilling", &["--type", "technical"]);
    assert_eq!(room_type(&r, "05"), "technical");
    // A later create without --type keeps it.
    r.create("05", "grilling", &[]);
    assert_eq!(room_type(&r, "05"), "technical");
}

#[test]
fn a_create_never_changes_a_rooms_type_and_an_unknown_type_is_refused() {
    // from test/seam1/38-room-types.test.ts ("a create never changes a room's
    // type, and an unknown type is refused")
    let r = Rooms::new();
    r.create("06", "grilling", &["--type", "domain"]);

    let args = r.create_args("06", "grilling", &["--type", "technical"]);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let line = r.refused(Some("t-room-06"), "06", &args, None);
    assert_eq!(
        line,
        "agent-flow room create: room 06 is a domain room: a create never changes its type"
    );

    // An unknown type is a usage error, exit 2 (`--help` lists the types).
    let before = r.w.snapshot();
    let args = r.create_args("06", "grilling", &["--type", "design"]);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = r.run(Some("t-room-06"), "06", &args, None);
    assert_eq!(
        (out.code, out.out.len(), out.err.as_slice()),
        (
            2,
            0,
            &["agent-flow room: invalid value \"design\" for --type <TYPE>".to_owned()][..]
        ),
        "{out:?}"
    );
    assert_eq!(r.w.snapshot(), before);
    assert_eq!(room_type(&r, "06"), "domain");
}

#[test]
fn the_docs_name_the_room_types() {
    // from test/seam1/38-room-types.test.ts ("matt-board docs names the room types")
    let r = Rooms::new();
    let out = r.w.fixture.run(&["docs"]);
    assert_eq!(out.code, 0, "{out:?}");
    assert!(
        out.out
            .iter()
            .any(|l| l == "room types: domain, technical, experience"),
        "{out:?}"
    );
}

#[test]
fn the_ticket_node_takes_its_ticket_type_and_kind_from_its_rooms_record() {
    // new in agent-flow (ticket 18; ADR 0049): before its room, ticket 04's
    // header `Type: grilling` names its kind and no Ticket type; once the
    // room exists its Record wins, and an old room with no type gives none.
    let r = Rooms::new();
    let before = r.model(None);
    let n04 = node(&before, "decision:04");
    assert_eq!(
        json!([n04["typeBadge"], n04["roomKind"]]),
        json!([null, "grilling"])
    );

    r.create("04", "prototype", &["--type", "experience"]);
    r.create("05", "grilling", &[]);
    let model = r.model(None);
    let n04 = node(&model, "decision:04");
    assert_eq!(
        json!([n04["typeBadge"], n04["roomKind"], n04["ticketType"]]),
        json!(["experience", "prototype", "grilling"])
    );
    // Room 05's header says `prototype`; its Record says grilling, no type.
    let n05 = node(&model, "decision:05");
    assert_eq!(
        json!([n05["typeBadge"], n05["roomKind"]]),
        json!([null, "grilling"])
    );
}
