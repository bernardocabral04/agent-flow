//! Frame files and thread rows for the fake T3 (ownership decision O7).
//!
//! - A frame file is the recorded format, one `{"dir":"out"|"in","frame"}`
//!   row per line (`crates/t3/fixtures/t3-0.1.15/README.md`): [`load`] reads
//!   one, [`write`] builds one, and `FakeT3::replay` plays it.
//! - A thread row is one `thread.updated` thread from a recorded scene
//!   ([`thread_row`]), which a test changes ([`with`]) and hands to
//!   `FakeT3::set_thread`.
//! - The T3 token: [`issue_token`] scripts the `t3` fake's
//!   `t3 auth session issue` with a session carrying only the two
//!   orchestration scopes, so the daemon's reach can connect.
//! - [`reach`], a fixture helper (`Fixture::builder().with(frames::reach)`):
//!   T3's Environment id in the fixture home, which the daemon needs to
//!   start, and the `t3` fake issuing [`TOKEN`].

use std::path::Path;

use serde_json::{Value, json};

use crate::fake_t3::{Dir, parse_frames, scene};
use crate::fixture::Setup;
use crate::support::programs::{Answer, Programs};

/// The token every fixture's `t3` fake issues by default.
pub const TOKEN: &str = "fake-t3-token-0d6c2b";

/// The argv the daemon's reach runs to issue its token.
pub const ISSUE_ARGV: [&str; 10] = [
    "auth",
    "session",
    "issue",
    "--scope",
    "orchestration:read",
    "--scope",
    "orchestration:operate",
    "--label",
    "agent-flow daemon",
    "--json",
];

/// T3's Environment id the [`reach`] helper writes (ADR 0031).
pub const ENVIRONMENT: &str = "env-af-reach";

/// Marks a fixture built by [`reach`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reach;

/// A fixture helper: T3's Environment id in the fixture home, as T3 writes
/// it, and the `t3` fake issuing [`TOKEN`], so the daemon starts and its
/// reach connects to the fake T3.
pub fn reach(setup: &mut Setup<'_>) -> Reach {
    let file = setup.home().join(".t3/userdata/environment-id");
    std::fs::create_dir_all(file.parent().expect("its folder")).expect("T3's userdata");
    std::fs::write(&file, format!("{ENVIRONMENT}\n")).expect("T3's Environment id");
    issue_token(&Programs::new(&setup.root().join("fakes")));
    Reach
}

/// A frame file's frames.
pub fn load(path: &Path) -> Vec<(Dir, Value)> {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|err| panic!("frame file {}: {err}", path.display()));
    parse_frames(&text, &path.display().to_string())
}

/// Writes these frames as a frame file.
pub fn write(path: &Path, frames: &[(Dir, Value)]) {
    let text: String = frames
        .iter()
        .map(|(dir, frame)| {
            let dir = match dir {
                Dir::Out => "out",
                Dir::In => "in",
            };
            format!("{}\n", json!({ "dir": dir, "frame": frame }))
        })
        .collect();
    std::fs::write(path, text).unwrap_or_else(|err| panic!("frame file {}: {err}", path.display()));
}

/// The last `thread.updated` thread of `scene_name` (of the thread `thread`,
/// when given).
pub fn thread_row(scene_name: &str, thread: Option<&str>) -> Value {
    scene(scene_name)
        .into_iter()
        .filter(|(dir, frame)| *dir == Dir::In && frame["_tag"] == "Chunk")
        .flat_map(|(_, frame)| frame["values"].as_array().cloned().unwrap_or_default())
        .filter(|value| value["kind"] == "thread.updated")
        .map(|value| value["thread"].clone())
        .rfind(|row| thread.is_none_or(|thread| row["id"] == thread))
        .unwrap_or_else(|| panic!("scene {scene_name} shows no such thread"))
}

/// `row` with these fields set (`("id", json!("t-1"))`, `("status", json!("failed"))`).
pub fn with(mut row: Value, fields: &[(&str, Value)]) -> Value {
    for (key, value) in fields {
        row[*key] = value.clone();
    }
    row
}

/// The JSON `t3 auth session issue --json` prints for `token`, with only the
/// two orchestration scopes and a 30-day life from now.
pub fn issued(token: &str) -> String {
    issued_between(token, jiff::Timestamp::now(), 30 * 24 * 3_600_000)
}

/// The same, issued at `at` epoch milliseconds (a test clock's reading) with
/// a life of `life` milliseconds.
pub fn issued_at(token: &str, at: u64, life: u64) -> String {
    let at = jiff::Timestamp::from_millisecond(i64::try_from(at).expect("epoch ms"))
        .expect("a timestamp");
    issued_between(token, at, life)
}

fn issued_between(token: &str, now: jiff::Timestamp, life: u64) -> String {
    let expires = now
        .checked_add(jiff::SignedDuration::from_millis(
            i64::try_from(life).expect("a life in milliseconds"),
        ))
        .expect("an expiry");
    json!({
        "sessionId": "5b1f6a1e-0000-4000-8000-00000000fa3e",
        "token": token,
        "method": "bearer-access-token",
        "scopes": ["orchestration:read", "orchestration:operate"],
        "issuedAt": now.to_string(),
        "expiresAt": expires.to_string(),
    })
    .to_string()
}

/// Scripts the `t3` fake to issue [`TOKEN`].
pub fn issue_token(programs: &Programs) {
    programs
        .t3()
        .answer(Answer::new(&["auth", "session", "issue", "**"]).stdout(&issued(TOKEN)));
}
