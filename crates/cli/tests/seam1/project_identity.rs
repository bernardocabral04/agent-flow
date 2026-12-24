//! An effort named by its Project through the binary (ticket 23; ADR 0043,
//! 0044; spec "The effort's identity", "The compiler", "The CLI"): `open`
//! stamps main's T3 project from the daemon's facts, or nothing when the
//! daemon cannot name it, and the effort model, home's cards, the Settled
//! rows and the attention items carry one Project and one compiled effort
//! name: T3's live name, else the stamp's, else the Repo name.
//!
//! The daemon's project cache (ticket 24; ADR 0043): a rename in T3 renames
//! every effort of the Project, a Settled one included; the name T3 last
//! showed holds while T3 is away, across a daemon restart, and once T3
//! removed the Project; with the cache empty, the stamp's.
//!
//! A Project's icon (ticket 25; ADR 0043, 0012): the daemon asks T3 for
//! the icon of every Project on its shell without an explicit icon, GETs
//! the bytes once per hash, keeps them in the project cache by hash, and
//! serves them on `GET /api/projects/:project/icon/:hash`; the model's mark
//! is the image by its hash. Atlas's root holds an image from the start
//! (`fake_t3::atlas_icon`), every other root none.
//!
//! These cases restart the daemon as soon as it answers, so one here also
//! holds that a daemon stops cleanly from its first connection on (ticket 54).
//!
//! T3 is the fake T3 with `synthetic-projects`' five projects on its shell
//! (ticket 15); main's thread is shown in one of them, or in none.

use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use agent_flow_schema::status_record::StatusOp;
use agent_flow_schema::vocab::{EffortId, Writer};
use agent_flow_store::journal_write::append_status_write;
use serde_json::{Value, json};

use crate::api::WRITE;
use crate::fixture::{ARRIVAL, DAEMON_START_ATTEMPTS, Fixture, POLL, Spawned};
use crate::status_record::{MAIN_THREAD, World, lines, ops};
use crate::support::clock::T0;
use crate::support::frames;

/// `synthetic-projects`' Lighthouse: a Lucide `rocket` in violet.
pub const LIGHTHOUSE: &str = "5a7e2c1d-0000-4000-8000-0000000015a2";

/// `synthetic-projects`' Atlas: no explicit icon, an image in its root.
pub const ATLAS: &str = "5a7e2c1d-0000-4000-8000-0000000015a1";

/// `synthetic-projects`' Plain: no explicit icon, and no image.
pub const PLAIN: &str = "5a7e2c1d-0000-4000-8000-0000000015a5";

/// Plain's workspace root.
const PLAIN_ROOT: &str = "/srv/t3-fixture/plain";

/// A project id T3's shell does not hold.
const UNKNOWN: &str = "5a7e2c1d-0000-4000-8000-0000000015ff";

/// A grace for the daemon to stop.
const STOP_GRACE: Duration = Duration::from_secs(10);

/// A world whose daemon's reach follows the fake T3 with the five projects
/// on its shell; returns once the facts hold them.
pub fn on_t3() -> World {
    on_t3_for(1)
}

/// [`on_t3`], the fake's tape holding the shell for `starts` daemon starts.
fn on_t3_for(starts: usize) -> World {
    let scenes: Vec<&str> = ["shell-subscribe", "synthetic-projects"].repeat(starts);
    let world = World::with(Fixture::builder().t3_scenes(&scenes).with(frames::reach));
    facts_once(&world.fixture, "the five projects", |facts| {
        facts["projects"].as_array().is_some_and(|p| p.len() == 5)
    });
    world
}

/// T3 shows main's thread in `project`; returns once the facts say so.
pub fn show_main_in(world: &World, project: &str) {
    world.fixture.t3().set_thread(&frames::with(
        frames::thread_row("launch-thread", None),
        &[("id", json!(MAIN_THREAD)), ("projectId", json!(project))],
    ));
    facts_once(&world.fixture, "main's thread", |facts| {
        facts["threads"].as_array().is_some_and(|threads| {
            threads
                .iter()
                .any(|t| t["thread"] == MAIN_THREAD && t["project"] == project)
        })
    });
}

/// T3 renames Lighthouse; returns once the facts say so.
pub fn rename_lighthouse(world: &World, title: &str) {
    world.fixture.t3().set_project(&frames::with(
        crate::fake_t3::project_row(LIGHTHOUSE, "/srv/t3-fixture/lighthouse"),
        &[("title", json!(title))],
    ));
    facts_once(&world.fixture, "the renamed project", |facts| {
        facts["projects"].as_array().is_some_and(|p| {
            p.iter()
                .any(|p| p["id"] == LIGHTHOUSE && p["title"] == title)
        })
    });
}

/// The daemon's facts once `done` holds of them.
fn facts_once(fixture: &Fixture, what: &str, done: impl Fn(&Value) -> bool) -> Value {
    let started = Instant::now();
    loop {
        let answer = crate::operate::ask(fixture, &json!({ "op": "facts", "effort": null }));
        if answer["kind"] == "facts" && done(&answer["facts"]) {
            return answer["facts"].clone();
        }
        assert!(
            started.elapsed() < ARRIVAL,
            "the facts never showed {what}: {answer}"
        );
        std::thread::sleep(POLL);
    }
}

/// Lighthouse as the model serves it, named `name`: its explicit icon, and
/// T3's derived monogram for `name`.
fn lighthouse(name: &str, monogram: Value) -> Value {
    json!({
        "id": LIGHTHOUSE,
        "name": name,
        "mark": { "kind": "lucide", "name": "rocket", "color": "violet" },
        "monogram": monogram,
    })
}

/// No Project: the Repo name `repo` and the folder.
fn no_project(repo: &str) -> Value {
    json!({ "id": null, "name": repo, "mark": { "kind": "folder" }, "monogram": null })
}

/// Home, as the fixture's device reads it.
fn home(world: &World) -> Value {
    let answer = world.fixture.http().get("/api/home", &[]);
    assert_eq!(answer.status, 200, "{answer:?}");
    answer.body
}

/// Home's entry for `effort` in its list `list` (`efforts`, `settled`).
fn entry(home: &Value, list: &str, effort: &str) -> Value {
    home[list]
        .as_array()
        .and_then(|l| l.iter().find(|e| e["effort"] == effort))
        .cloned()
        .unwrap_or_else(|| panic!("{effort} is not in home's {list}: {home}"))
}

/// Main opens a hard stop in `effort`: one attention item.
fn ask(world: &World, effort: &str) {
    let card = json!({ "title": "Ship it?", "body": "Pick one.", "options": [
        { "letter": "A", "text": "Yes" }, { "letter": "B", "text": "No" }
    ] });
    world.record_in(
        effort,
        "main",
        &["ask-open", "hard-stop"],
        Some(&card.to_string()),
    );
}

/// Asserts `value`'s name and Project, and that it carries no `title`.
fn named(value: &Value, name: &str, project: &Value) {
    assert_eq!(value["name"], name, "{value}");
    assert_eq!(&value["project"], project, "{value}");
    assert_eq!(value.get("title"), None, "{value}");
}

/// Asserts every attention item of the model and of its home card names
/// the effort `name`.
fn items_named(model: &Value, card: &Value, name: &str) {
    for items in [&model["attention"], &card["waiting"]] {
        let items = items.as_array().expect("items");
        assert!(!items.is_empty(), "no attention item");
        for item in items {
            assert_eq!(item["effortTitle"], name, "{item}");
        }
    }
}

#[test]
fn open_stamps_mains_project_and_every_view_names_the_effort_by_it() {
    let world = on_t3();
    show_main_in(&world, LIGHTHOUSE);
    let effort = world.open(&["--title", "Offline sync"]);
    assert_eq!(
        ops(&world.journal(&effort))[0]["project"],
        json!({ "id": LIGHTHOUSE, "title": "Lighthouse" })
    );
    ask(&world, &effort);

    let name = "Lighthouse · Offline sync";
    let project = lighthouse("Lighthouse", json!({ "text": "LE", "color": "sky" }));
    let model = world.model(&effort, None);
    named(&model, name, &project);
    assert_eq!(model["subtitle"], "Offline sync");
    let card = entry(&home(&world), "efforts", &effort);
    named(&card, name, &project);
    assert_eq!(card["subtitle"], "Offline sync");
    items_named(&model, &card, name);

    // Live: T3 renames the Project, and every view follows.
    rename_lighthouse(&world, "Lighthouse Two");
    let name = "Lighthouse Two · Offline sync";
    let monogram = json!({ "text": "LT", "color": "yellow" });
    let model = world.model(&effort, None);
    assert_eq!(model["name"], name);
    assert_eq!(model["project"]["name"], "Lighthouse Two");
    assert_eq!(model["project"]["monogram"], monogram);
    // The recorded row carries no icon: T3's derived monogram is the mark.
    assert_eq!(
        model["project"]["mark"],
        json!({ "kind": "monogram", "text": "LT", "color": "yellow" })
    );
    let card = entry(&home(&world), "efforts", &effort);
    assert_eq!(card["name"], name);
    items_named(&model, &card, name);
}

#[test]
fn open_stamps_nothing_when_the_daemon_cannot_name_mains_project_and_still_opens() {
    let world = on_t3();
    let fields = |effort: &str| -> Vec<String> {
        let op = &ops(&world.journal(effort))[0];
        op.as_object()
            .expect("the open op")
            .keys()
            .cloned()
            .collect()
    };
    let unstamped = [
        "environment",
        "main",
        "repoRoot",
        "scratchDir",
        "title",
        "verb",
    ];

    // Main's thread is not on T3's shell.
    let unknown = world.open(&["--title", "Offline sync"]);
    assert_eq!(fields(&unknown), unstamped);

    // Main's thread names a project T3's shell does not hold.
    show_main_in(&world, UNKNOWN);
    let elsewhere = world.open(&["--title", "Offline sync"]);
    assert_eq!(fields(&elsewhere), unstamped);

    // The daemon is down: no answer within the Board answer wait.
    let World {
        fixture,
        daemon,
        repo,
    } = world;
    assert!(daemon.stop(STOP_GRACE).success());
    let root = repo.display().to_string();
    let scratch = repo
        .join(crate::status_record::SCRATCH)
        .display()
        .to_string();
    let mut command = fixture.command(&["open", "--repo", &root, "--scratch", &scratch]);
    command.env("T3CODE_THREAD_ID", MAIN_THREAD);
    let out = crate::fixture::Outcome::of(&command.output().expect("the binary runs"));
    assert_eq!((out.code, out.err.as_slice()), (0, &[][..]), "{out:?}");
    let down = out.out[0].clone();
    let journal = fixture
        .instance()
        .status_journal(&down)
        .expect("a journal path");
    let text = std::fs::read_to_string(&journal).expect("the journal");
    assert!(!text.contains("\"project\""), "{text}");
    let op = &lines(&journal)[0]["op"];
    let keys: Vec<&String> = op.as_object().expect("the open op").keys().collect();
    assert_eq!(
        keys,
        ["environment", "main", "repoRoot", "scratchDir", "verb"]
    );
    assert_eq!(op["main"]["threadId"], MAIN_THREAD);
}

/// Writes an effort's `open` line through the store, stamped with
/// Lighthouse as T3 named it then (`Old Lighthouse`), main on
/// [`MAIN_THREAD`], titled `title`.
pub fn opened_stamped(world: &World, effort: &str, title: &str) {
    let instance = world.instance();
    let op: StatusOp = serde_json::from_value(json!({
        "verb": "open",
        "repoRoot": world.root(),
        "scratchDir": world.scratch(),
        "title": title,
        "environment": instance.environment_id().expect("an id").as_str(),
        "main": { "harness": "claude-t3", "threadId": MAIN_THREAD },
        "project": { "id": LIGHTHOUSE, "title": "Old Lighthouse" },
    }))
    .expect("an open op");
    let id = EffortId::try_from(effort).expect("an effort id");
    append_status_write(&instance, &id, &Writer::main(), op).expect("the open lands");
}

/// Two stamped efforts: `live` waiting on a hard stop, and `done`, merged
/// and settled. Returns their ids.
fn stamped_efforts(world: &World) -> (&'static str, &'static str) {
    let (live, done) = ("live-2025-12-12", "done-2025-12-12");
    opened_stamped(world, live, "Offline sync");
    ask(world, live);
    opened_stamped(world, done, "Csv import");
    let merged = json!({ "merged": { "at": T0, "url": "https://github.com/b/repo/pull/3" },
                         "checkFailed": null });
    let path = world.instance().pr_fact(done).expect("the PR fact's path");
    std::fs::write(path, merged.to_string()).expect("the merged fact");
    world.clock().advance(Duration::from_secs(60));
    let settled = world
        .fixture
        .http()
        .post(&format!("/api/efforts/{done}/settle"), &WRITE, "{}");
    assert_eq!(settled.status, 200, "{settled:?}");
    (live, done)
}

/// Asserts the two stamped efforts read their Project as `project` named
/// `name` in the model, home's card, the Settled row and the items.
fn stamped_named(world: &World, project: &Value) {
    let (live, done) = ("live-2025-12-12", "done-2025-12-12");
    let name = project["name"].as_str().expect("a name");
    let model = world.model(live, None);
    named(&model, &format!("{name} · Offline sync"), project);
    let home = home(world);
    let card = entry(&home, "efforts", live);
    named(&card, &format!("{name} · Offline sync"), project);
    items_named(&model, &card, &format!("{name} · Offline sync"));
    let row = entry(&home, "settled", done);
    named(&row, &format!("{name} · Csv import"), project);
    named(
        &world.model(done, None),
        &format!("{name} · Csv import"),
        project,
    );
}

#[test]
fn the_name_is_t3s_live_one_else_the_stamps_on_the_model_cards_settled_rows_and_items() {
    // Live: T3 names the stamped id, whatever the stamp said.
    let world = on_t3();
    stamped_efforts(&world);
    stamped_named(
        &world,
        &lighthouse("Lighthouse", json!({ "text": "LE", "color": "sky" })),
    );

    // T3 away, and the project cache empty: the stamp's name, with T3's
    // derived monogram for it.
    let world = World::new();
    stamped_efforts(&world);
    let monogram = json!({ "text": "OL", "color": "violet" });
    stamped_named(
        &world,
        &json!({
            "id": LIGHTHOUSE,
            "name": "Old Lighthouse",
            "mark": { "kind": "monogram", "text": "OL", "color": "violet" },
            "monogram": monogram,
        }),
    );
}

#[test]
fn an_unstamped_effort_t3_does_not_know_is_named_by_its_repo_name() {
    let mut world = on_t3();
    world
        .repo
        .push(".t3/worktrees/bakery/effort-backend-339657ab2088acf5");
    std::fs::create_dir_all(world.scratch()).expect("the worktree scratch directory");
    let effort = world.open(&["--title", "Bakery Backend"]);
    ask(&world, &effort);
    let model = world.model(&effort, None);
    named(&model, "bakery · Bakery Backend", &no_project("bakery"));
    let card = entry(&home(&world), "efforts", &effort);
    named(&card, "bakery · Bakery Backend", &no_project("bakery"));
    items_named(&model, &card, "bakery · Bakery Backend");
}

/// Lighthouse after [`rename_lighthouse`] to `Lighthouse Two`: the recorded
/// row carries no icon, so T3's derived monogram is its mark.
fn lighthouse_two() -> Value {
    json!({
        "id": LIGHTHOUSE,
        "name": "Lighthouse Two",
        "mark": { "kind": "monogram", "text": "LT", "color": "yellow" },
        "monogram": { "text": "LT", "color": "yellow" },
    })
}

/// The world's daemon stopped, then started again over the same fixture.
fn restarted(world: World) -> World {
    let World {
        fixture,
        daemon,
        repo,
    } = world;
    assert!(daemon.stop(STOP_GRACE).success());
    let daemon = fixture.daemon();
    World {
        fixture,
        daemon,
        repo,
    }
}

#[test]
fn a_rename_in_t3_renames_every_effort_of_the_project_a_settled_one_included() {
    let world = on_t3();
    stamped_efforts(&world);
    stamped_named(
        &world,
        &lighthouse("Lighthouse", json!({ "text": "LE", "color": "sky" })),
    );
    rename_lighthouse(&world, "Lighthouse Two");
    stamped_named(&world, &lighthouse_two());
}

#[test]
fn the_cache_names_the_project_while_t3_is_away_across_a_daemon_restart() {
    let world = on_t3();
    let (live, _) = stamped_efforts(&world);
    rename_lighthouse(&world, "Lighthouse Two");
    cached_once(&world, "Lighthouse Two");

    // T3 stops answering and the daemon restarts: its reach sees no project,
    // and the cache names the Project as T3 last showed it, not the stamp.
    world.fixture.t3().stop_answering();
    let world = restarted(world);
    let facts = crate::operate::ask(&world.fixture, &json!({ "op": "facts", "effort": null }));
    assert_eq!(facts["facts"]["answers"], false, "{facts}");
    stamped_named(&world, &lighthouse_two());
    let out = world.fixture.run(&["show", live]);
    assert_eq!(out.code, 0, "{out:?}");
    assert_eq!(
        out.out[0],
        format!("effort: {live} · Lighthouse Two · Offline sync")
    );
}

#[test]
fn a_project_removed_from_t3_keeps_its_cached_name() {
    let world = on_t3();
    stamped_efforts(&world);
    rename_lighthouse(&world, "Lighthouse Two");
    world.fixture.t3().remove_project(LIGHTHOUSE);
    // The shell's pushes land in order: once main's thread shows, the
    // removal before it has landed too.
    show_main_in(&world, UNKNOWN);
    stamped_named(&world, &lighthouse_two());
}

/// The project cache's index as the daemon last wrote it, read whole.
fn cached_title(world: &World) -> Option<String> {
    let path = world.instance().project_cache_index();
    let index: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    index["projects"][LIGHTHOUSE]["title"]
        .as_str()
        .map(str::to_owned)
}

/// Returns once the project cache's index names Lighthouse `title`: the
/// daemon wrote it, so a restart from here finds it.
fn cached_once(world: &World, title: &str) {
    let started = Instant::now();
    while cached_title(world).as_deref() != Some(title) {
        assert!(
            started.elapsed() < ARRIVAL,
            "the project cache never held {title}"
        );
        std::thread::sleep(POLL);
    }
}

#[test]
fn a_cache_write_that_fails_is_logged_once_at_warn_and_the_daemon_keeps_serving() {
    let world = on_t3();
    let (live, _) = stamped_efforts(&world);
    cached_once(&world, "Lighthouse");

    // A folder where the index goes: no write can replace it.
    let index = world.instance().project_cache_index();
    std::fs::remove_file(&index).expect("the index");
    std::fs::create_dir(&index).expect("a folder in its place");
    rename_lighthouse(&world, "Lighthouse Two");
    rename_lighthouse(&world, "Lighthouse Three");
    let warned = |stderr: &str| stderr.matches("project cache not written").count();
    world
        .daemon
        .wait_for("the failed write's warn", ARRIVAL, |d| {
            warned(&d.stderr()) > 0
        });
    let model = world.model(live, None);
    assert_eq!(model["name"], "Lighthouse Three · Offline sync");

    // Writable again: the next change writes the index, once the one
    // before it was tried, and the failure was logged once.
    std::fs::remove_dir(&index).expect("the folder");
    rename_lighthouse(&world, "Lighthouse Four");
    cached_once(&world, "Lighthouse Four");
    let stderr = world.daemon.stderr();
    assert_eq!(warned(&stderr), 1, "{stderr}");
    let line = stderr
        .lines()
        .find(|l| l.contains("project cache not written"))
        .expect("the warn line");
    assert!(line.contains("WARN"), "{line}");
}

// ---------------------------------------------------------------------------
// A Project's icon (ticket 25)

/// ADR 0012's image policy, which every icon answer carries.
const IMAGE_POLICY: &str =
    "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; sandbox";

/// The icon route's path for `project` at `hash`.
fn icon_path(project: &str, hash: &str) -> String {
    format!("/api/projects/{project}/icon/{hash}")
}

/// A GET of `path` from the fixture's device, signed, through the gate,
/// with `headers`: its raw answer, bytes and all.
fn signed_get(world: &World, path: &str, headers: &[(&str, &str)]) -> crate::images::Got {
    let instance = world.instance();
    let serve_url = instance.serve_url().expect("a serve URL").to_owned();
    let iat = i64::try_from(crate::support::device_key::now_ms(&instance) / 1000).expect("seconds");
    let proof = crate::support::device_key::DeviceKey::fixture().proof(
        "GET",
        &format!("{serve_url}{path}"),
        iat,
        &crate::support::device_key::new_jti(),
    );
    let mut all = vec![(crate::fixture::DPOP, proof.as_str())];
    all.extend_from_slice(headers);
    crate::images::Got::fetch(instance.api_port(), "GET", path, &all)
}

/// The effort's model once its Project's mark is `mark`.
fn marked_once(world: &World, effort: &str, mark: &Value) -> Value {
    let started = Instant::now();
    loop {
        let model = world.model(effort, None);
        if &model["project"]["mark"] == mark {
            return model;
        }
        assert!(
            started.elapsed() < ARRIVAL,
            "the mark never became {mark}: {}\n{}",
            model["project"],
            world.daemon.stderr()
        );
        std::thread::sleep(POLL);
    }
}

/// An image mark by `hash`.
fn image(hash: &str) -> Value {
    json!({ "kind": "image", "hash": hash })
}

/// An effort opened with main's thread in `project`.
fn opened_in(world: &World, project: &str) -> String {
    show_main_in(world, project);
    world.open(&["--title", "Offline sync"])
}

#[test]
fn t3s_image_icon_is_the_marks_hash_and_the_icon_route_serves_its_bytes() {
    use crate::fake_t3::{ATLAS_HASH, PNG_ICON};
    let world = on_t3();
    let effort = opened_in(&world, ATLAS);
    marked_once(&world, &effort, &image(ATLAS_HASH));

    let icon = signed_get(&world, &icon_path(ATLAS, ATLAS_HASH), &[]);
    assert_eq!(icon.status, 200, "{icon:?}");
    assert_eq!(icon.bytes, PNG_ICON);
    assert_eq!(icon.header("content-type"), Some("image/png"));
    assert_eq!(icon.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(icon.header("content-security-policy"), Some(IMAGE_POLICY));
    assert_eq!(
        icon.header("cross-origin-resource-policy"),
        Some("same-origin")
    );
    assert_eq!(icon.header("cache-control"), Some("no-store"));

    // The daemon GETs T3's signed URL with no token, once.
    let gets = world.fixture.t3().asset_gets();
    assert_eq!(gets.len(), 1, "{gets:?}");
    assert!(
        gets[0]
            .path
            .ends_with(&format!("/v{ATLAS_HASH}-favicon.png")),
        "{gets:?}"
    );
    assert_eq!(gets[0].authorization, None);
}

#[test]
fn the_icon_route_refuses_an_unknown_project_or_hash_and_sits_behind_the_gate_and_session() {
    use crate::fake_t3::ATLAS_HASH;
    use crate::support::whois::{FORWARDED_FOR, LOGIN_HEADER, UNLISTED_DEVICE};
    use agent_flow_store::instance::PAGE_ORIGIN;
    let world = on_t3();
    let effort = opened_in(&world, ATLAS);
    marked_once(&world, &effort, &image(ATLAS_HASH));
    let path = icon_path(ATLAS, ATLAS_HASH);
    let http = world.fixture.http();
    let refusal =
        |answer: &crate::fixture::HttpAnswer| (answer.status, answer.code().map(str::to_owned));
    let not_found = (404, Some("not-found".to_owned()));

    // Unknown: a project the cache does not hold, another project's hash,
    // a hash the cache does not hold.
    let other_hash = "0".repeat(64);
    for unknown in [
        icon_path(UNKNOWN, ATLAS_HASH),
        icon_path(LIGHTHOUSE, ATLAS_HASH),
        icon_path(ATLAS, &other_hash),
    ] {
        let answer = http.get(&unknown, &[]);
        assert_eq!(refusal(&answer), not_found, "{unknown}: {answer:?}");
        assert_eq!(answer.header("content-security-policy"), Some(IMAGE_POLICY));
        assert_eq!(answer.header("x-content-type-options"), Some("nosniff"));
    }
    // A segment that is no hash, or no project id, reads like gone (ADR
    // 0012), and the refusal echoes neither.
    for bad in [
        icon_path(ATLAS, "not-a-hash"),
        icon_path("not a project", ATLAS_HASH),
    ] {
        let answer = http.get(&bad.replace(' ', "%20"), &[]);
        assert_eq!(refusal(&answer), not_found, "{bad}: {answer:?}");
        let line = answer.error().unwrap_or_default();
        assert!(
            !line.contains("not-a-hash") && !line.contains("not a project"),
            "{line}"
        );
    }

    // The gate and the session (API-2, API-8).
    let unlisted = http.get(&path, &[(FORWARDED_FOR, UNLISTED_DEVICE.ip)]);
    assert_eq!(refusal(&unlisted), (403, Some("gate".to_owned())));
    let unserved = world
        .fixture
        .http()
        .without_header(LOGIN_HEADER)
        .get(&path, &[]);
    assert_eq!(refusal(&unserved), (403, Some("gate".to_owned())));
    let unsigned = world.fixture.http().unsigned().get(&path, &[]);
    assert_eq!(refusal(&unsigned), (401, Some("session".to_owned())));

    // A read answers CORS for the page's origin alone (API-3).
    let page = http.get(&path, &[("origin", PAGE_ORIGIN)]);
    assert_eq!(page.status, 200, "{page:?}");
    assert_eq!(
        page.header("access-control-allow-origin"),
        Some(PAGE_ORIGIN)
    );
    let evil = http.get(&path, &[("origin", "https://evil.example")]);
    assert_eq!(evil.header("access-control-allow-origin"), None, "{evil:?}");

    // A lapsed session.
    world
        .clock()
        .advance(Duration::from_secs(31 * 24 * 60 * 60));
    let lapsed = world.fixture.http().get(&path, &[]);
    assert_eq!(refusal(&lapsed), (401, Some("session".to_owned())));
}

/// T3 now finds `asset` in Plain's root, and says so with a
/// `project.updated` of Plain.
fn plain_finds(world: &World, asset: Option<crate::fake_t3::Asset>) {
    let t3 = world.fixture.t3();
    t3.set_asset(PLAIN_ROOT, asset);
    t3.set_project(&crate::fake_t3::project_row(PLAIN, PLAIN_ROOT));
}

#[test]
fn an_ico_and_an_avif_icon_are_served_and_an_unsupported_type_is_refused() {
    use crate::fake_t3::{Asset, PNG_ICON};
    let world = on_t3();
    let effort = opened_in(&world, PLAIN);
    let ico_hash = "1".repeat(64);
    let avif_hash = "2".repeat(64);
    let bmp_hash = "3".repeat(64);
    let ico: &[u8] = b"\0\0\x01\0\x01\0 plain icon";
    let avif: &[u8] = b"\0\0\0\x1cftypavif\0\0\0\0avifmif1miaf";

    for (name, hash, bytes, kind) in [
        // A file name T3 URL-encodes.
        ("fav icon.ico", &ico_hash, ico, "image/vnd.microsoft.icon"),
        ("icon.avif", &avif_hash, avif, "image/avif"),
    ] {
        plain_finds(&world, Some(Asset::new(name, hash, bytes)));
        marked_once(&world, &effort, &image(hash));
        let icon = signed_get(&world, &icon_path(PLAIN, hash), &[]);
        assert_eq!(
            (icon.status, icon.header("content-type")),
            (200, Some(kind)),
            "{icon:?}"
        );
        assert_eq!(icon.bytes, bytes);
    }
    // The avif replaced the ico: one hash per Project, the old bytes gone.
    let old = world.fixture.http().get(&icon_path(PLAIN, &ico_hash), &[]);
    assert_eq!(old.status, 404, "{old:?}");

    // An `.icns` is served as the PNG T3 serves in its place, and replaces
    // the avif.
    let icns_hash = "7".repeat(64);
    plain_finds(
        &world,
        Some(Asset::new("AppIcon.icns", &icns_hash, PNG_ICON)),
    );
    marked_once(&world, &effort, &image(&icns_hash));
    let icon = signed_get(&world, &icon_path(PLAIN, &icns_hash), &[]);
    assert_eq!(
        (icon.status, icon.header("content-type")),
        (200, Some("image/png")),
        "{icon:?}"
    );
    let replaced = world.fixture.http().get(&icon_path(PLAIN, &avif_hash), &[]);
    assert_eq!(replaced.status, 404, "{replaced:?}");

    // A type the Board does not serve: not stored, the failure logged at
    // warn, and the monogram drawn, never the image T3 moved on from
    // (ticket 33).
    let monogram = world.model(&effort, None)["project"]["monogram"].clone();
    let derived = json!({ "kind": "monogram", "text": "PN", "color": monogram["color"] });
    plain_finds(
        &world,
        Some(Asset::new("favicon.bmp", &bmp_hash, b"BM bitmap")),
    );
    world
        .daemon
        .wait_for("the unsupported icon's warn", ARRIVAL, |d| {
            d.stderr()
                .contains("the icon's type is not one the Board serves")
        });
    let refused = world.fixture.http().get(&icon_path(PLAIN, &bmp_hash), &[]);
    assert_eq!(refused.status, 404, "{refused:?}");
    marked_once(&world, &effort, &derived);
    let dropped = world.fixture.http().get(&icon_path(PLAIN, &icns_hash), &[]);
    assert_eq!(dropped.status, 404, "{dropped:?}");

    // Bytes that are not their type's are refused too, from a held image.
    plain_finds(
        &world,
        Some(Asset::new("AppIcon.icns", &icns_hash, PNG_ICON)),
    );
    marked_once(&world, &effort, &image(&icns_hash));
    plain_finds(
        &world,
        Some(Asset::new("favicon.png", &bmp_hash, b"not a png")),
    );
    world
        .daemon
        .wait_for("the wrong type's warn", ARRIVAL, |d| {
            d.stderr().contains("the icon is not a PNG image")
        });
    marked_once(&world, &effort, &derived);
    bytes_go(&world, &icns_hash);

    // T3 finds no icon any more: the derived monogram still.
    plain_finds(&world, None);
    marked_once(&world, &effort, &derived);
}

// Ticket 34, finding D3 (ADR 0043 "Icons": the Board shows exactly the icon
// T3 shows): T3 serves a favicon's file as it is and the browser reads its
// bytes, so an icon is stored and served under the type its bytes carry.
#[test]
fn an_icon_whose_bytes_are_another_supported_type_than_its_name_is_served_as_its_bytes_type() {
    use crate::fake_t3::{Asset, PNG_ICON};
    let world = on_t3();
    let effort = opened_in(&world, PLAIN);
    let png_hash = "4".repeat(64);
    let avif_hash = "5".repeat(64);
    let heic_hash = "6".repeat(64);
    // An AVIF whose major brand is `mif1`, `avif` among its compatible
    // brands (a 28-byte `ftyp` box).
    let avif: &[u8] = b"\0\0\0\x1cftypmif1\0\0\0\0mif1avifmiaf then the image";
    // The same box with no AVIF brand: a HEIC, which the Board does not serve.
    let heic: &[u8] = b"\0\0\0\x1cftypmif1\0\0\0\0mif1heicmiaf then the image";

    for (name, hash, bytes, kind) in [
        // A PNG a favicon generator saved as `favicon.ico`.
        ("favicon.ico", &png_hash, PNG_ICON, "image/png"),
        ("icon.avif", &avif_hash, avif, "image/avif"),
    ] {
        plain_finds(&world, Some(Asset::new(name, hash, bytes)));
        marked_once(&world, &effort, &image(hash));
        let icon = signed_get(&world, &icon_path(PLAIN, hash), &[]);
        assert_eq!(
            (icon.status, icon.header("content-type")),
            (200, Some(kind)),
            "{name}: {icon:?}"
        );
        assert_eq!(icon.header("x-content-type-options"), Some("nosniff"));
        assert_eq!(icon.bytes, bytes, "{name}");
    }

    // Bytes of no type the Board serves: the monogram, and one warn.
    let monogram = world.model(&effort, None)["project"]["monogram"].clone();
    let derived = json!({ "kind": "monogram", "text": "PN", "color": monogram["color"] });
    plain_finds(&world, Some(Asset::new("icon.avif", &heic_hash, heic)));
    world
        .daemon
        .wait_for("the wrong type's warn", ARRIVAL, |d| {
            d.stderr().contains("the icon is not a AVIF image")
        });
    marked_once(&world, &effort, &derived);
    let refused = world.fixture.http().get(&icon_path(PLAIN, &heic_hash), &[]);
    assert_eq!(refused.status, 404, "{refused:?}");
}

/// The hashes of every asset GET the fake took, in order.
fn fetched(world: &World) -> Vec<String> {
    world
        .fixture
        .t3()
        .asset_gets()
        .iter()
        .filter_map(|get| {
            let name = get.path.rsplit('/').next()?;
            Some(name.strip_prefix('v')?.split('-').next()?.to_owned())
        })
        .collect()
}

#[test]
fn the_icon_survives_a_restart_and_a_new_hash_after_project_updated_is_fetched_once() {
    use crate::fake_t3::{ATLAS_HASH, ATLAS_ROOT, Asset, PNG_ICON};
    let world = on_t3_for(2);
    let effort = opened_in(&world, ATLAS);
    marked_once(&world, &effort, &image(ATLAS_HASH));

    // T3 away and the daemon restarted: the cache still holds the image.
    world.fixture.t3().stop_answering();
    let world = restarted(world);
    marked_once(&world, &effort, &image(ATLAS_HASH));
    let icon = signed_get(&world, &icon_path(ATLAS, ATLAS_HASH), &[]);
    assert_eq!((icon.status, icon.bytes.as_slice()), (200, PNG_ICON));

    // T3 back, past the reach's backoff on the test clock: the restarted
    // daemon asks for Atlas's icon again, and the same hash is not fetched.
    let asked = |frames: &[Value]| {
        frames
            .iter()
            .filter(|f| {
                f["tag"] == "assets.createUrl" && f["payload"]["resource"]["cwd"] == ATLAS_ROOT
            })
            .count()
    };
    let before = asked(&world.fixture.t3().received());
    world.fixture.t3().answer_again();
    let started = Instant::now();
    while asked(&world.fixture.t3().received()) == before {
        assert!(
            started.elapsed() < ARRIVAL,
            "the restarted daemon never asked again"
        );
        // Past any backoff the reach armed (capped at 30 s).
        world
            .clock()
            .advance_and_wake(&world.fixture, Duration::from_secs(31));
        std::thread::sleep(Duration::from_millis(200));
    }
    // A rename after it lands behind it: once the model shows it, the
    // createUrl answer was taken in.
    rename_atlas(&world, "Atlas Two");
    assert_eq!(fetched(&world), [ATLAS_HASH]);

    // A new icon in Atlas's root: its hash is fetched once, the old bytes go.
    let new_hash = "4".repeat(64);
    world.fixture.t3().set_asset(
        ATLAS_ROOT,
        Some(Asset::new("favicon.png", &new_hash, PNG_ICON)),
    );
    rename_atlas(&world, "Atlas Three");
    marked_once(&world, &effort, &image(&new_hash));
    rename_atlas(&world, "Atlas Four");
    assert_eq!(fetched(&world), [ATLAS_HASH, new_hash.as_str()]);
    let old = world.fixture.http().get(&icon_path(ATLAS, ATLAS_HASH), &[]);
    assert_eq!(old.status, 404, "{old:?}");
    bytes_go(&world, ATLAS_HASH);
}

/// T3 renames Atlas (a `project.updated`); returns once the facts say so.
fn rename_atlas(world: &World, title: &str) {
    use crate::fake_t3::ATLAS_ROOT;
    world.fixture.t3().set_project(&frames::with(
        crate::fake_t3::project_row(ATLAS, ATLAS_ROOT),
        &[("title", json!(title))],
    ));
    facts_once(&world.fixture, "the renamed Atlas", |facts| {
        facts["projects"]
            .as_array()
            .is_some_and(|p| p.iter().any(|p| p["id"] == ATLAS && p["title"] == title))
    });
}

#[test]
fn a_project_with_no_effort_and_a_settled_efforts_project_get_icons_and_a_removed_one_keeps_it() {
    use crate::fake_t3::{ATLAS_HASH, PNG_ICON};
    // No effort at all: Atlas's icon is fetched because it is on the shell.
    let world = on_t3();
    let started = Instant::now();
    while signed_get(&world, &icon_path(ATLAS, ATLAS_HASH), &[]).status != 200 {
        assert!(started.elapsed() < ARRIVAL, "Atlas's icon never served");
        std::thread::sleep(POLL);
    }

    // A Settled effort of Atlas carries its image.
    let done = "done-2025-12-12";
    let instance = world.instance();
    let op: StatusOp = serde_json::from_value(json!({
        "verb": "open",
        "repoRoot": world.root(),
        "scratchDir": world.scratch(),
        "title": "Csv import",
        "environment": instance.environment_id().expect("an id").as_str(),
        "main": { "harness": "claude-t3", "threadId": MAIN_THREAD },
        "project": { "id": ATLAS, "title": "Atlas" },
    }))
    .expect("an open op");
    let id = EffortId::try_from(done).expect("an effort id");
    append_status_write(&instance, &id, &Writer::main(), op).expect("the open lands");
    let merged = json!({ "merged": { "at": T0, "url": "https://github.com/b/repo/pull/3" },
                         "checkFailed": null });
    std::fs::write(instance.pr_fact(done).expect("a path"), merged.to_string()).expect("merged");
    world.clock().advance(Duration::from_secs(60));
    let settled = world
        .fixture
        .http()
        .post(&format!("/api/efforts/{done}/settle"), &WRITE, "{}");
    assert_eq!(settled.status, 200, "{settled:?}");
    let row = entry(&home(&world), "settled", done);
    assert_eq!(row["project"]["mark"], image(ATLAS_HASH), "{row}");

    // T3 removes Atlas: its name and icon hold.
    world.fixture.t3().remove_project(ATLAS);
    show_main_in(&world, UNKNOWN);
    let row = entry(&home(&world), "settled", done);
    assert_eq!(row["project"]["mark"], image(ATLAS_HASH), "{row}");
    assert_eq!(row["project"]["name"], "Atlas", "{row}");
    let icon = signed_get(&world, &icon_path(ATLAS, ATLAS_HASH), &[]);
    assert_eq!((icon.status, icon.bytes.as_slice()), (200, PNG_ICON));
}

#[test]
fn a_failed_or_hung_asset_get_leaves_the_monogram_and_logs_one_warn() {
    use crate::fake_t3::{Asset, PNG_ICON, Serve};
    let world = on_t3();
    let effort = opened_in(&world, PLAIN);
    let monogram = world.model(&effort, None)["project"]["monogram"].clone();
    let derived =
        json!({ "kind": "monogram", "text": monogram["text"], "color": monogram["color"] });
    let warned = |stderr: &str| stderr.matches("project icon not fetched").count();

    // A failed GET, twice: one warn, the monogram.
    let failing = Asset::new("favicon.png", &"5".repeat(64), PNG_ICON).served(Serve::Fail);
    plain_finds(&world, Some(failing.clone()));
    world
        .daemon
        .wait_for("the failed GET's warn", ARRIVAL, |d| {
            warned(&d.stderr()) == 1
        });
    plain_finds(&world, Some(failing));
    let started = Instant::now();
    while world.fixture.t3().asset_gets().len() < 2 {
        assert!(started.elapsed() < ARRIVAL, "the second GET never came");
        std::thread::sleep(POLL);
    }
    // Once a later push lands, the second failure was handled.
    show_main_in(&world, PLAIN);
    assert_eq!(world.model(&effort, None)["project"]["mark"], derived);
    let stderr = world.daemon.stderr();
    assert_eq!(warned(&stderr), 1, "{stderr}");
    let line = stderr
        .lines()
        .find(|l| l.contains("project icon not fetched"))
        .expect("the warn");
    assert!(line.contains("WARN") && line.contains("500"), "{line}");

    // A GET that hangs past the outbound timeout: a warn of its own, the
    // monogram still.
    let hanging = Asset::new("favicon.png", &"6".repeat(64), PNG_ICON).served(Serve::Hang);
    plain_finds(&world, Some(hanging));
    world
        .daemon
        .wait_for("the hung GET's warn", Duration::from_secs(30), |d| {
            d.stderr().contains("no answer within 10 s")
        });
    assert_eq!(world.model(&effort, None)["project"]["mark"], derived);
    assert_eq!(warned(&world.daemon.stderr()), 2);
}

/// `hash`'s bytes in the project cache are gone, within [`ARRIVAL`].
fn bytes_go(world: &World, hash: &str) {
    let bytes = world
        .instance()
        .project_icon(&agent_flow_schema::model::IconHash::try_from(hash).expect("a hash"));
    let started = Instant::now();
    while bytes.exists() {
        assert!(started.elapsed() < ARRIVAL, "{hash}'s bytes stayed");
        std::thread::sleep(POLL);
    }
}

// Fix-forward of ticket 25 (ticket 33): T3 shows the new icon, so a held
// image whose refresh fails is drawn as the monogram, never the old one.
#[test]
fn a_new_hash_that_fails_or_hangs_draws_the_monogram_never_the_held_image() {
    use crate::fake_t3::{Asset, PNG_ICON, Serve};
    let world = on_t3();
    let effort = opened_in(&world, PLAIN);
    let monogram = world.model(&effort, None)["project"]["monogram"].clone();
    let derived =
        json!({ "kind": "monogram", "text": monogram["text"], "color": monogram["color"] });
    let (a, b, c) = ("a".repeat(64), "b".repeat(64), "c".repeat(64));
    plain_finds(&world, Some(Asset::new("favicon.png", &a, PNG_ICON)));
    marked_once(&world, &effort, &image(&a));

    // T3 names B, whose GET fails: the monogram, and A is retired.
    plain_finds(
        &world,
        Some(Asset::new("favicon.png", &b, PNG_ICON).served(Serve::Fail)),
    );
    marked_once(&world, &effort, &derived);
    let old = world.fixture.http().get(&icon_path(PLAIN, &a), &[]);
    assert_eq!(old.status, 404, "{old:?}");
    bytes_go(&world, &a);

    // A later `project.updated` with B served: B.
    plain_finds(&world, Some(Asset::new("favicon.png", &b, PNG_ICON)));
    marked_once(&world, &effort, &image(&b));

    // T3 names C, whose GET hangs past the outbound timeout: the monogram,
    // never B, and one warn per line.
    plain_finds(
        &world,
        Some(Asset::new("favicon.png", &c, PNG_ICON).served(Serve::Hang)),
    );
    world
        .daemon
        .wait_for("the hung GET's warn", Duration::from_secs(30), |d| {
            d.stderr().contains("no answer within 10 s")
        });
    marked_once(&world, &effort, &derived);
    bytes_go(&world, &b);
    let stderr = world.daemon.stderr();
    assert_eq!(
        stderr.matches("project icon not fetched").count(),
        2,
        "{stderr}"
    );

    // B again, then an answer whose icon URL the Board cannot read (no
    // `v<hash>-<name>`): T3 moved on, so the monogram, never B.
    plain_finds(&world, Some(Asset::new("favicon.png", &b, PNG_ICON)));
    marked_once(&world, &effort, &image(&b));
    plain_finds(
        &world,
        Some(Asset::new("favicon.png", "not-a-hash", PNG_ICON)),
    );
    marked_once(&world, &effort, &derived);
    bytes_go(&world, &b);
}

#[test]
fn the_effort_image_route_still_takes_adr_0012s_types_only() {
    // The icon route takes `.ico` and `.avif`; the effort image route, from
    // the same type table, does not (ticket 25).
    let e = crate::images::Opened::new();
    for (name, bytes) in [
        ("images/a.ico", &b"\0\0\x01\0\x01\0 icon"[..]),
        (
            "images/a.avif",
            &b"\0\0\0\x1cftypavif\0\0\0\0avifmif1miaf"[..],
        ),
    ] {
        let path = e.put(&e.at(name), bytes);
        let got = e.get(&e.image_url(&path));
        assert_eq!(got.refusal(), (404, Some("not-found".to_owned())), "{name}");
    }
}

#[test]
fn an_old_hash_keeps_its_bytes_while_the_index_that_names_it_cannot_be_written() {
    use std::os::unix::fs::PermissionsExt;

    use crate::fake_t3::{ATLAS_HASH, ATLAS_ROOT, Asset, PNG_ICON};
    let world = on_t3();
    let effort = opened_in(&world, ATLAS);
    marked_once(&world, &effort, &image(ATLAS_HASH));

    // The cache's folder read-only: the index naming the old hash stays,
    // and no write can replace it (the icons' own folder stays writable).
    let index = world.instance().project_cache_index();
    let folder = index.parent().expect("the cache's folder").to_owned();
    let mode = |bits: u32| {
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(bits))
            .expect("the folder's mode");
    };
    mode(0o555);
    let new_hash = "8".repeat(64);
    world.fixture.t3().set_asset(
        ATLAS_ROOT,
        Some(Asset::new("favicon.png", &new_hash, PNG_ICON)),
    );
    rename_atlas(&world, "Atlas Two");
    // The new bytes are held, and the index that would name them fails.
    let new_bytes = world.instance().project_icon(
        &agent_flow_schema::model::IconHash::try_from(new_hash.as_str()).expect("a hash"),
    );
    let started = Instant::now();
    while !new_bytes.exists() {
        assert!(started.elapsed() < ARRIVAL, "the new bytes never came");
        std::thread::sleep(POLL);
    }
    world
        .daemon
        .wait_for("the failed write's warn", ARRIVAL, |d| {
            d.stderr().contains("project cache not written")
        });
    // The index still names the old hash, and its bytes are served.
    let icon = signed_get(&world, &icon_path(ATLAS, ATLAS_HASH), &[]);
    // The model never names a hash the route cannot serve (ticket 34,
    // finding D1): whichever hash its mark names is answered 200, so the
    // page never keeps the monogram for the session.
    let model = world.model(&effort, None);
    let named = model["project"]["mark"]["hash"]
        .as_str()
        .unwrap_or_else(|| panic!("an image mark: {}", model["project"]))
        .to_owned();
    let of_model = signed_get(&world, &icon_path(ATLAS, &named), &[]);
    mode(0o755);
    assert_eq!(
        (icon.status, icon.bytes.as_slice()),
        (200, PNG_ICON),
        "{icon:?}"
    );
    assert_eq!(
        (of_model.status, of_model.bytes.as_slice()),
        (200, PNG_ICON),
        "the model names {named}: {of_model:?}"
    );
    // The name is the live one all the while.
    assert_eq!(
        model["project"]["name"], "Atlas Two",
        "{}",
        model["project"]
    );

    // Writable again: the next write names the new hash, the model
    // follows, and the old bytes go.
    rename_atlas(&world, "Atlas Three");
    marked_once(&world, &effort, &image(&new_hash));
    bytes_go(&world, ATLAS_HASH);
    let icon = signed_get(&world, &icon_path(ATLAS, &new_hash), &[]);
    assert_eq!((icon.status, icon.bytes.as_slice()), (200, PNG_ICON));
}

// Ticket 34, finding D1: the model's image is the one the index names, so
// when a write that failed lands at last, at a T3 view that moves nothing
// else, the model an open page holds is compiled again and follows it.
#[test]
fn a_held_model_follows_the_index_write_that_names_a_new_hash_at_last() {
    use std::os::unix::fs::PermissionsExt;

    use crate::fake_t3::{ATLAS_HASH, ATLAS_ROOT, Asset, PNG_ICON};
    let world = World::with(
        Fixture::builder()
            .env("AGENT_FLOW_LOG", "debug")
            .t3_scenes(&["shell-subscribe", "synthetic-projects"])
            .with(frames::reach),
    );
    facts_once(&world.fixture, "the five projects", |facts| {
        facts["projects"].as_array().is_some_and(|p| p.len() == 5)
    });
    let effort = opened_in(&world, ATLAS);
    marked_once(&world, &effort, &image(ATLAS_HASH));
    // The daemon's debug lines that name the effort and hold `what`.
    let logged = |what: &str| {
        world
            .daemon
            .stderr()
            .lines()
            .filter(|line| line.contains(what) && line.contains(effort.as_str()))
            .count()
    };

    // A page holds the effort open: its stream, then its read.
    let minted = world
        .fixture
        .http()
        .post("/api/events-ticket", &WRITE, "{}");
    assert_eq!(minted.status, 200, "{minted:?}");
    let ticket = minted.body["ticket"].as_str().expect("a ticket");
    let stream = crate::events::open_with(&world.fixture, ticket);
    assert_eq!(stream.status, 200);
    let started = Instant::now();
    while logged("why=\"subscribe\"") == 0 {
        assert!(started.elapsed() < ARRIVAL, "the effort was never held");
        world.model(&effort, None);
        std::thread::sleep(POLL);
    }

    // The index cannot be written while T3 finds a new icon.
    let index = world.instance().project_cache_index();
    let folder = index.parent().expect("the cache's folder").to_owned();
    let mode = |bits: u32| {
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(bits))
            .expect("the folder's mode");
    };
    mode(0o555);
    let new_hash = "8".repeat(64);
    world.fixture.t3().set_asset(
        ATLAS_ROOT,
        Some(Asset::new("favicon.png", &new_hash, PNG_ICON)),
    );
    let before_rename = logged("why=\"change\"");
    rename_atlas(&world, "Atlas Two");
    world
        .daemon
        .wait_for("the failed write's warn", ARRIVAL, |d| {
            d.stderr().contains("project cache not written")
        });
    // The rename's own compile of the held model has landed, so it cannot
    // pass for the one the write brings below.
    let started = Instant::now();
    while logged("why=\"change\"") == before_rename {
        assert!(started.elapsed() < ARRIVAL, "the rename never compiled");
        std::thread::sleep(POLL);
    }
    let new_bytes = world.instance().project_icon(
        &agent_flow_schema::model::IconHash::try_from(new_hash.as_str()).expect("a hash"),
    );
    let started = Instant::now();
    while !new_bytes.exists() {
        assert!(started.elapsed() < ARRIVAL, "the new bytes never came");
        std::thread::sleep(POLL);
    }
    mode(0o755);

    // T3 shows the same Project again: nothing of its facts moves, the
    // write lands, and the held model is compiled again for the new hash.
    let compiled = logged("why=\"change\"");
    world.fixture.t3().set_project(&frames::with(
        crate::fake_t3::project_row(ATLAS, ATLAS_ROOT),
        &[("title", json!("Atlas Two"))],
    ));
    bytes_go(&world, ATLAS_HASH);
    let started = Instant::now();
    while logged("why=\"change\"") == compiled {
        assert!(
            started.elapsed() < ARRIVAL,
            "the held model never followed the write:\n{}",
            world.daemon.stderr()
        );
        std::thread::sleep(POLL);
    }
    marked_once(&world, &effort, &image(&new_hash));
    stream.close();
}

#[test]
fn an_svg_icon_is_checked_whole_so_its_svg_element_may_come_late() {
    use crate::fake_t3::Asset;
    let world = on_t3();
    let effort = opened_in(&world, PLAIN);
    // A prolog and a comment past the first 512 bytes, a multi-byte
    // character among them, then the `<svg` element.
    let svg = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- {} -->\n<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1 1\"/>\n",
        "é".repeat(400)
    );
    assert!(svg.find("<svg").expect("an svg element") > 512);
    let hash = "9".repeat(64);
    plain_finds(&world, Some(Asset::new("logo.svg", &hash, svg.as_bytes())));
    marked_once(&world, &effort, &image(&hash));
    let icon = signed_get(&world, &icon_path(PLAIN, &hash), &[]);
    assert_eq!(
        (icon.status, icon.header("content-type")),
        (200, Some("image/svg+xml")),
        "{icon:?}"
    );
    assert_eq!(icon.bytes, svg.as_bytes());
}

#[test]
fn bytes_a_project_names_again_or_another_project_shares_are_never_removed() {
    use crate::fake_t3::{ATLAS_HASH, Asset, PNG_ICON};
    let world = on_t3();
    let effort = opened_in(&world, PLAIN);
    let (a, b) = ("a".repeat(64), "b".repeat(64));
    let served = |hash: &str| {
        let icon = signed_get(&world, &icon_path(PLAIN, hash), &[]);
        assert_eq!(
            (icon.status, icon.bytes.as_slice()),
            (200, PNG_ICON),
            "{hash}: {icon:?}"
        );
    };

    // A, then B, then A again: A's bytes are served at the end.
    for hash in [&a, &b, &a] {
        plain_finds(&world, Some(Asset::new("favicon.png", hash, PNG_ICON)));
        marked_once(&world, &effort, &image(hash));
        served(hash);
    }
    // Once a later write has pruned, A is still there and B is gone.
    rename_atlas(&world, "Atlas Two");
    bytes_go(&world, &b);
    served(&a);

    // Plain takes Atlas's bytes, then leaves them: Atlas keeps them.
    plain_finds(
        &world,
        Some(Asset::new("favicon.png", ATLAS_HASH, PNG_ICON)),
    );
    marked_once(&world, &effort, &image(ATLAS_HASH));
    plain_finds(&world, None);
    let monogram = world.model(&effort, None)["project"]["monogram"].clone();
    marked_once(
        &world,
        &effort,
        &json!({ "kind": "monogram", "text": monogram["text"], "color": monogram["color"] }),
    );
    rename_atlas(&world, "Atlas Three");
    let icon = signed_get(&world, &icon_path(ATLAS, ATLAS_HASH), &[]);
    assert_eq!(
        (icon.status, icon.bytes.as_slice()),
        (200, PNG_ICON),
        "{icon:?}"
    );
}

#[test]
fn a_start_sweeps_what_a_crash_left_in_the_icons_folder() {
    use crate::fake_t3::{ATLAS_HASH, PNG_ICON};
    let world = on_t3();
    let effort = opened_in(&world, ATLAS);
    marked_once(&world, &effort, &image(ATLAS_HASH));
    let folder = world.instance().project_icons_dir();
    let temp = folder.join(format!("{}.0123.tmp", "c".repeat(64)));
    let unnamed = folder.join("d".repeat(64));
    std::fs::write(&temp, b"half an icon").expect("a temp file");
    std::fs::write(&unnamed, PNG_ICON).expect("unnamed bytes");

    world.fixture.t3().stop_answering();
    let world = restarted(world);
    marked_once(&world, &effort, &image(ATLAS_HASH));
    assert!(
        !temp.exists() && !unnamed.exists(),
        "the crash's leftovers stayed"
    );
    let icon = signed_get(&world, &icon_path(ATLAS, ATLAS_HASH), &[]);
    assert_eq!((icon.status, icon.bytes.as_slice()), (200, PNG_ICON));
}

#[test]
fn a_start_that_cannot_read_the_index_removes_no_icon_bytes() {
    use std::os::unix::fs::PermissionsExt;

    use crate::fake_t3::{ATLAS_HASH, PNG_ICON};
    let world = on_t3();
    let effort = opened_in(&world, ATLAS);
    marked_once(&world, &effort, &image(ATLAS_HASH));
    let index = world.instance().project_cache_index();
    let bytes = world
        .instance()
        .project_icon(&agent_flow_schema::model::IconHash::try_from(ATLAS_HASH).expect("a hash"));
    let written = std::fs::read(&index).expect("the index");
    world.fixture.t3().stop_answering();
    let mut world = world;

    // An index the start cannot read, then one that is not JSON, then one
    // that holds no projects: each start removes no byte, and says so.
    let unreadable = |index: &std::path::Path| {
        std::fs::set_permissions(index, std::fs::Permissions::from_mode(0o000))
            .expect("the index's mode");
    };
    for (spoil, why) in [
        (
            &unreadable as &dyn Fn(&std::path::Path),
            "Permission denied",
        ),
        (
            &|index: &std::path::Path| std::fs::write(index, "not json").expect("the index"),
            "the index is not JSON",
        ),
        (
            &|index: &std::path::Path| std::fs::write(index, "{}").expect("the index"),
            "the index holds no projects",
        ),
    ] {
        spoil(&index);
        world = restarted(world);
        std::fs::set_permissions(&index, std::fs::Permissions::from_mode(0o644))
            .expect("the index's mode");
        assert!(bytes.exists(), "a start removed the bytes ({why})");
        let stderr = world.daemon.stderr();
        let line = stderr
            .lines()
            .find(|l| l.contains("the project icons were not swept"))
            .unwrap_or_else(|| panic!("no warn ({why}): {stderr}"));
        assert!(line.contains("WARN"), "{line}");
        std::fs::write(&index, &written).expect("the index back");
    }

    // The index read again: the next start keeps the bytes it names, and
    // they are served.
    world = restarted(world);
    assert!(bytes.exists());
    let icon = signed_get(&world, &icon_path(ATLAS, ATLAS_HASH), &[]);
    assert_eq!((icon.status, icon.bytes.as_slice()), (200, PNG_ICON));
}

/// How many starts the case below stops: with the handler installed after
/// the bind, nearly every first one ended on the signal.
const EARLY_STOPS: usize = 5;

/// A daemon that took its first connection just now, on its own fixture;
/// one whose port another server took is started again on a fresh fixture
/// ([`Fixture::daemon`] looks only every [`POLL`], long after the bind).
fn just_connected() -> (Fixture, Spawned) {
    for _ in 0..DAEMON_START_ATTEMPTS {
        let fixture = Fixture::builder().build();
        let socket = fixture.instance().local_socket();
        let daemon = fixture.spawn(&["daemon"]);
        let started = Instant::now();
        while !daemon.stderr().contains("Address already in use") {
            if UnixStream::connect(&socket).is_ok() {
                return (fixture, daemon);
            }
            assert!(
                started.elapsed() < ARRIVAL,
                "the daemon never took a connection: {}",
                daemon.stderr()
            );
            // No sleep: the caller's stop must land right after the bind.
            std::thread::yield_now();
        }
    }
    panic!("the daemon found a port taken {DAEMON_START_ATTEMPTS} times")
}

#[test]
fn a_daemon_stopped_the_moment_its_socket_takes_a_connection_stops_cleanly() {
    // New in agent-flow (ticket 54): a daemon whose handler was installed
    // after its socket was bound died on a SIGTERM that came between the
    // two, its socket file left behind.
    for start in 1..=EARLY_STOPS {
        let (fixture, daemon) = just_connected();
        let status = daemon.stop(STOP_GRACE);
        assert!(status.success(), "start {start} ended with {status}");
        let socket = fixture.instance().local_socket();
        assert!(!socket.exists(), "start {start} left its socket file");
    }
}

// ---------------------------------------------------------------------------
// T3's scratch Project (ticket 39; ADR 0043's 2026-12-17 amendment)

/// T3's scratch "No project" Project: its workspace root is T3's scratch
/// root, and T3 marks it with a Lucide `message-square-dashed` in gray.
const SCRATCH_PROJECT: &str = "5a7e2c1d-0000-4000-8000-0000000015b0";

/// T3's scratch root: the `scratchWorkspaceRoot` of its `ServerConfig`.
const SCRATCH_ROOT: &str = "/srv/t3-fixture/.t3/scratch";

/// T3 resolves its scratch root and shows its scratch Project; returns
/// once the facts mark it scratch.
fn on_scratch(world: &World) {
    let t3 = world.fixture.t3();
    t3.set_project(&frames::with(
        crate::fake_t3::project_row(SCRATCH_PROJECT, SCRATCH_ROOT),
        &[
            ("title", json!("No project")),
            (
                "projectIcon",
                json!({ "kind": "lucide", "name": "message-square-dashed", "color": "gray" }),
            ),
        ],
    ));
    // T3 compares the roots resolved (`path.resolve`): a trailing `/` is
    // the same root.
    t3.set_scratch_root(Some(&format!("{SCRATCH_ROOT}/")));
    facts_once(&world.fixture, "the scratch project", |facts| {
        facts["projects"].as_array().is_some_and(|p| {
            p.iter()
                .any(|p| p["id"] == SCRATCH_PROJECT && p["scratch"] == true)
        })
    });
}

/// Writes an effort's `open` line through the store, stamped with T3's
/// scratch Project as `open` stamped it before ticket 39, main on
/// [`MAIN_THREAD`], titled `title`.
fn opened_on_scratch(world: &World, effort: &str, title: &str) {
    let instance = world.instance();
    let op: StatusOp = serde_json::from_value(json!({
        "verb": "open",
        "repoRoot": world.root(),
        "scratchDir": world.scratch(),
        "title": title,
        "environment": instance.environment_id().expect("an id").as_str(),
        "main": { "harness": "claude-t3", "threadId": MAIN_THREAD },
        "project": { "id": SCRATCH_PROJECT, "title": "No project" },
    }))
    .expect("an open op");
    let id = EffortId::try_from(effort).expect("an effort id");
    append_status_write(&instance, &id, &Writer::main(), op).expect("the open lands");
}

/// The Repo name of the world's repo.
const REPO_NAME: &str = crate::status_record::REPO;

#[test]
fn a_scratch_stamp_follows_mains_current_project_and_its_icon() {
    let world = on_t3();
    on_scratch(&world);
    let effort = "voice-2025-12-12";
    opened_on_scratch(&world, effort, "T3 voice");
    ask(&world, effort);

    // Main's thread still on the scratch Project: the Repo name, never
    // "No project".
    show_main_in(&world, SCRATCH_PROJECT);
    let name = format!("{REPO_NAME} · T3 voice");
    let model = world.model(effort, None);
    named(&model, &name, &no_project(REPO_NAME));
    let card = entry(&home(&world), "efforts", effort);
    named(&card, &name, &no_project(REPO_NAME));
    items_named(&model, &card, &name);

    // "Turn into project": main's thread moves to Lighthouse, and the
    // effort follows it, with its icon, unopened again.
    show_main_in(&world, LIGHTHOUSE);
    let name = "Lighthouse · T3 voice";
    let project = lighthouse("Lighthouse", json!({ "text": "LE", "color": "sky" }));
    let model = world.model(effort, None);
    named(&model, name, &project);
    let card = entry(&home(&world), "efforts", effort);
    named(&card, name, &project);
    items_named(&model, &card, name);
    let out = world.fixture.run(&["show", effort]);
    assert_eq!(out.code, 0, "{out:?}");
    assert_eq!(out.out[0], format!("effort: {effort} · {name}"));
}

#[test]
fn open_from_a_scratch_thread_stamps_nothing() {
    let world = on_t3();
    on_scratch(&world);
    show_main_in(&world, SCRATCH_PROJECT);
    let effort = world.open(&["--title", "T3 voice"]);
    let op = &ops(&world.journal(&effort))[0];
    let keys: Vec<&String> = op.as_object().expect("the open op").keys().collect();
    assert_eq!(
        keys,
        [
            "environment",
            "main",
            "repoRoot",
            "scratchDir",
            "title",
            "verb"
        ]
    );
    named(
        &world.model(&effort, None),
        &format!("{REPO_NAME} · T3 voice"),
        &no_project(REPO_NAME),
    );
}

/// Returns once the project cache's index marks the scratch Project.
fn scratch_cached_once(world: &World) {
    let started = Instant::now();
    loop {
        let path = world.instance().project_cache_index();
        let index: Option<Value> = std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        if index.is_some_and(|index| index["projects"][SCRATCH_PROJECT]["scratch"] == true) {
            return;
        }
        assert!(
            started.elapsed() < ARRIVAL,
            "the project cache never marked the scratch project"
        );
        std::thread::sleep(POLL);
    }
}

#[test]
fn with_the_daemon_down_a_scratch_stamp_gives_the_repo_name() {
    let world = on_t3();
    on_scratch(&world);
    let effort = "voice-2025-12-12";
    opened_on_scratch(&world, effort, "T3 voice");
    scratch_cached_once(&world);
    let World {
        fixture, daemon, ..
    } = world;
    assert!(daemon.stop(STOP_GRACE).success());
    let out = fixture.run(&["show", effort]);
    assert_eq!(out.code, 0, "{out:?}");
    assert_eq!(
        out.out[0],
        format!("effort: {effort} · {REPO_NAME} · T3 voice")
    );
}

/// Whether the facts mark the scratch Project.
fn scratch_marked(facts: &Value) -> bool {
    facts["projects"].as_array().is_some_and(|p| {
        p.iter()
            .any(|p| p["id"] == SCRATCH_PROJECT && p["scratch"] == true)
    })
}

#[test]
fn the_scratch_mark_follows_t3s_root_and_holds_while_t3_is_away_across_a_restart() {
    let world = on_t3();
    on_scratch(&world);
    let effort = "voice-2025-12-12";
    opened_on_scratch(&world, effort, "T3 voice");

    // T3 names no scratch root (an older T3): no Project is marked, live.
    world.fixture.t3().set_scratch_root(None);
    facts_once(&world.fixture, "no scratch mark", |facts| {
        !scratch_marked(facts)
            && facts["projects"]
                .as_array()
                .is_some_and(|p| p.iter().any(|p| p["id"] == SCRATCH_PROJECT))
    });
    // And names it again: the mark follows, and the cache keeps it.
    world.fixture.t3().set_scratch_root(Some(SCRATCH_ROOT));
    facts_once(&world.fixture, "the scratch mark again", scratch_marked);
    scratch_cached_once(&world);

    // T3 stops answering and the daemon restarts: the cache's mark holds,
    // so the scratch stamp still gives the Repo name, never "No project".
    world.fixture.t3().stop_answering();
    let world = restarted(world);
    let facts = crate::operate::ask(&world.fixture, &json!({ "op": "facts", "effort": null }));
    assert_eq!(facts["facts"]["answers"], false, "{facts}");
    named(
        &world.model(effort, None),
        &format!("{REPO_NAME} · T3 voice"),
        &no_project(REPO_NAME),
    );
}
