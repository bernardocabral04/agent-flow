//! `agent-flow cutover [<step>]`
//!
//! The Cutover from matt-board (spec "The Cutover"; ADR 0029, 0032, 0034;
//! CUT-1, CUT-2). With no step it lists the live matt-board efforts, step 1
//! of the spec (`live <name> (<effort>) <phase> open <tickets>`, a broken one as
//! `broken <effort> <why>`), which writes nothing and gates nothing; then one
//! `done|to do|agent work <id> <summary>` line per step of
//! [`CUTOVER_STEPS`], the spec's steps 2 to 11 in order. A step whose `done`
//! cannot be told (its program fails) lists as `to do`: running it says why.
//!
//! With a step it runs that one code step: refused while an earlier code
//! step is not done (`<step>: <earlier id> is not done`), `done <step>` when
//! its `done` already holds, else `ran <step>` after the lines the step
//! prints, once its `done` holds (else `<step>: ran, but it is still not
//! done`). A failure is one line, `agent-flow cutover: <step>: <reason>`,
//! exit 1; an unknown step is exit 2; an agent-work step is never run. It
//! never reads stdin and has no `--yes`: main runs a hard step only after
//! Bernardo answers its Consent ask.
//!
//! It reaches outside Agent Flow's directories only through the `programs`
//! adapters (`systemctl`, `tailscale`, `gh`, `git`, `bun`, and `ssh::remote` for
//! the Mac; EXE-3, EXE-4) and the paths the `Instance` names: matt-board's
//! directories, unit file, shim and Mod folder, and Claude's and Codex's
//! skills and settings (RS-10). Paths on the Mac are relative to the home
//! ssh lands in. `move-state` renames matt-board's state and config into
//! Agent Flow's directories, where the store's Legacy reader then reads them.
//! Each step is idempotent: its `done` reads the world, never a record of
//! its own.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use agent_flow_exec::ExecError;
use agent_flow_schema::model::{EffortModel, ModelNode, NodePhase};
use agent_flow_schema::vocab::Line;
use agent_flow_store::instance::Instance;
use agent_flow_store::legacy::{legacy_ids, settled_row};
use serde_json::Value;

use crate::io::{Exit, Io};
use crate::programs::{bun, gh, git, ssh, systemctl, tailscale};
use crate::refusal::failer;

/// A command line the docs print, parsed before it prints (VRB-9).
pub const EXAMPLE: &str = "cutover";

/// The step to run; none lists them.
#[derive(Debug, clap::Args)]
pub struct Args {
    /// One code step's id, from the list `agent-flow cutover` prints.
    pub step: Option<Line>,
}

/// One step of the Cutover (CUT-1).
#[derive(Debug, Clone, Copy)]
pub struct Step {
    /// Its id, as `agent-flow cutover <id>` takes it.
    pub id: &'static str,
    /// What it does, in the list's words.
    pub summary: &'static str,
    /// Code the verb runs, or agent work it only lists.
    pub kind: Kind,
}

/// Whether the verb runs a step.
#[derive(Debug, Clone, Copy)]
pub enum Kind {
    /// A code step: `done` reads whether it holds, `run` makes it hold and
    /// prints what it changed. Each fails with one reason.
    Code {
        done: fn(&Io) -> Result<bool, String>,
        run: fn(&mut Io) -> Result<(), String>,
    },
    /// One-off work an agent does at the same sitting: listed, never run.
    AgentWork,
}

/// The Cutover's steps after step 1's listing, in the spec's order. A new
/// step is added here and nowhere else (CUT-1).
pub const CUTOVER_STEPS: [Step; 10] = [
    Step {
        id: "release",
        summary: "run the box's first Release",
        kind: Kind::Code {
            done: release_done,
            run: release_run,
        },
    },
    Step {
        id: "stop-service",
        summary: "stop and disable matt-board.service",
        kind: Kind::Code {
            done: stop_service_done,
            run: stop_service_run,
        },
    },
    Step {
        id: "move-state",
        summary: "move matt-board's state and config into the Agent Flow directories",
        kind: Kind::Code {
            done: move_state_done,
            run: move_state_run,
        },
    },
    Step {
        id: "legacy",
        summary: "read every moved effort as a Legacy effort",
        kind: Kind::Code {
            done: legacy_done,
            run: legacy_run,
        },
    },
    Step {
        id: "remove-old",
        summary: "remove the old builds, the unit file, the shim, matt-board's skills and the Mod folder",
        kind: Kind::Code {
            done: remove_old_done,
            run: remove_old_run,
        },
    },
    Step {
        id: "rename-pass",
        summary: "rename every memory and skill that runs matt-board or a matt-* skill to Agent Flow",
        kind: Kind::AgentWork,
    },
    Step {
        id: "stop-board",
        summary: "stop serving svc:board and matt-board's ports 8446 and 8447, and remove the Mac's board.tail redirect agent",
        kind: Kind::Code {
            done: stop_board_done,
            run: stop_board_run,
        },
    },
    Step {
        id: "move-scratch",
        summary: "move this effort's scratch folder into the agent-flow repo",
        kind: Kind::AgentWork,
    },
    Step {
        id: "rewrite-citations",
        summary: "point the ADRs' scratch-folder citations at the matt-board repo on GitHub",
        kind: Kind::AgentWork,
    },
    Step {
        id: "archive-repo",
        summary: "archive the matt-board repo",
        kind: Kind::Code {
            done: archive_repo_done,
            run: archive_repo_run,
        },
    },
];

/// matt-board's user unit.
pub const MATT_BOARD_UNIT: &str = "matt-board.service";

/// The variable of Claude's `settings.json` that names the Mod folder.
const PLUGIN_DIRS: &str = "CLAUDE_CODE_PLUGIN_DIRS";

/// The skills matt-board ships (its repo's `skills/`): `remove-old` removes
/// these by name and never another folder.
pub const MATT_BOARD_SKILLS: [&str; 6] = [
    "matt-flow",
    "matt-lane",
    "matt-master-team-loop",
    "matt-room",
    "matt-status",
    "matt-team-loop",
];

/// matt-board's Tailscale Service.
pub const BOARD_SERVICE: &str = "svc:board";

/// The box's own serve ports that fronted matt-board, each with the loopback
/// port of matt-board's it proxied to (its install script's 8446 and 8447).
pub const MATT_BOARD_NODE_SERVES: [(u16, u16); 2] = [(8446, 4470), (8447, 4471)];

/// The Mac's `board.tail` redirect agent's launchd label (room 16).
pub const REDIRECT_AGENT: &str = "com.bernardo.board-redirect";

/// The redirect agent's plist on the Mac, relative to the home ssh lands in.
const REDIRECT_PLIST: &str = "Library/LaunchAgents/com.bernardo.board-redirect.plist";

/// The matt-board repo on GitHub.
pub const MATT_BOARD_REPO: &str = "bernardocabral04/matt-board";

/// The Release script the `release` step runs, under the repo.
const RELEASE_SCRIPT: &str = "scripts/release.ts";

/// Lists the steps, or runs one.
pub fn run(args: Args, io: &mut Io) -> Exit {
    let Args { step } = args;
    let fail = failer(io, "cutover");
    // VRB-5: an instance refused is exit 2.
    let instance = match io.instance() {
        Ok(instance) => instance.clone(),
        Err(err) => return fail.code(Exit::USAGE).fail(err),
    };
    let Some(step) = step else {
        list(&instance, io);
        return Exit::OK;
    };
    let id = step.as_str();
    let Some(index) = CUTOVER_STEPS.iter().position(|s| s.id == id) else {
        return fail
            .code(Exit::USAGE)
            .fail(format!("no step {id}; agent-flow cutover lists them"));
    };
    let Kind::Code { done, run } = CUTOVER_STEPS[index].kind else {
        return fail.fail(format!("{id}: agent work, never run by the verb"));
    };
    for earlier in &CUTOVER_STEPS[..index] {
        let Kind::Code { done, .. } = earlier.kind else {
            continue;
        };
        match done(io) {
            Ok(true) => {}
            Ok(false) => return fail.fail(format!("{id}: {} is not done", earlier.id)),
            Err(reason) => return fail.fail(format!("{id}: {reason}")),
        }
    }
    match done(io) {
        Ok(true) => {
            io.out(&format!("done {id}"));
            Exit::OK
        }
        Ok(false) => {
            if let Err(reason) = run(io) {
                return fail.fail(format!("{id}: {reason}"));
            }
            // A run that ended well but left its `done` false did not do
            // the step (a Release that exited 0 with no verified install).
            match done(io) {
                Ok(true) => {
                    io.out(&format!("ran {id}"));
                    Exit::OK
                }
                Ok(false) => fail.fail(format!("{id}: ran, but it is still not done")),
                Err(reason) => fail.fail(format!("{id}: {reason}")),
            }
        }
        Err(reason) => fail.fail(format!("{id}: {reason}")),
    }
}

/// Step 1, the live matt-board efforts, then one line per step.
fn list(instance: &Instance, io: &mut Io) {
    let mut live = 0;
    for effort in legacy_ids(instance) {
        let line = match settled_row(instance, &effort) {
            None => continue,
            Some(Err(broken)) => format!("broken {} {}", broken.effort, broken.error),
            Some(Ok(model)) if model.flags.finished.is_some() => continue,
            Some(Ok(model)) => live_line(&model),
        };
        live += 1;
        io.out(&line);
    }
    if live == 0 {
        io.out("no live matt-board effort");
    }
    for step in &CUTOVER_STEPS {
        let state = match step.kind {
            Kind::AgentWork => "agent work",
            Kind::Code { done, .. } => match done(io) {
                Ok(true) => "done",
                Ok(false) | Err(_) => "to do",
            },
        };
        io.out(&format!("{state} {} {}", step.id, step.summary));
    }
}

/// `live <name> (<effort>) <phase> open <tickets|none>` for one unfinished
/// effort: its name is its title, and its few words when it has them.
fn live_line(model: &EffortModel) -> String {
    let open: Vec<&str> = model
        .nodes
        .iter()
        .filter_map(|node| match node {
            ModelNode::Ticket(ticket) if ticket.node.phase != NodePhase::Done => {
                Some(ticket.label.as_str())
            }
            _ => None,
        })
        .collect();
    let open = if open.is_empty() {
        "none".to_owned()
    } else {
        open.join(", ")
    };
    let name = model.name.as_deref().unwrap_or(model.effort.as_str());
    format!("live {name} ({}) {} open {open}", model.effort, model.phase)
}

// --- Shared helpers -------------------------------------------------------

/// The `Instance`, from the same environment `run` built it from.
fn instance(io: &Io) -> Result<Instance, String> {
    Instance::from_env(&io.env).map_err(|err| err.to_string())
}

/// A program's failure as a step's reason (EXE-2).
fn exec(err: ExecError) -> String {
    err.to_string()
}

/// Whether anything (a file, a folder, a link) is at `path`.
fn present(path: &Path) -> Result<bool, String> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(false),
        Err(err) => Err(format!("cannot read {}: {err}", path.display())),
    }
}

/// Removes what is at `path`, a folder with all it holds (a link alone,
/// never what it points at), and prints `removed <path>`; nothing there is
/// nothing to do.
fn remove(io: &mut Io, path: &Path) -> Result<(), String> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(format!("cannot read {}: {err}", path.display())),
    };
    let removed = if meta.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    removed.map_err(|err| format!("cannot remove {}: {err}", path.display()))?;
    io.out(&format!("removed {}", path.display()));
    Ok(())
}

// --- release: the box's first Release ----------------------------------------

/// The Release has verified an install: only its last step moves `verified`.
fn release_done(io: &Io) -> Result<bool, String> {
    present(&instance(io)?.install_verified())
}

/// `bun run release` in the agent-flow repo, the caller's working directory;
/// the Release's lines, then `ran release`.
fn release_run(io: &mut Io) -> Result<(), String> {
    let repo = io.cwd.clone();
    if !repo.join(RELEASE_SCRIPT).is_file() {
        return Err(format!(
            "run it in the agent-flow repo: {} holds no {RELEASE_SCRIPT}",
            repo.display()
        ));
    }
    let out = bun::release(&repo).map_err(exec)?;
    for line in out.lines() {
        io.out(line);
    }
    Ok(())
}

// --- stop-service: matt-board.service stopped and disabled -------------------

/// Not running, and not started with the user manager: no `enabled*` or
/// `linked*` unit file state (`disabled`, or none at all after `remove-old`).
fn stop_service_done(_io: &Io) -> Result<bool, String> {
    let active = systemctl::active_state(MATT_BOARD_UNIT).map_err(exec)?;
    let file = systemctl::unit_file_state(MATT_BOARD_UNIT).map_err(exec)?;
    let starts = file.starts_with("enabled") || file.starts_with("linked");
    Ok(matches!(active.as_str(), "inactive" | "failed") && !starts)
}

fn stop_service_run(io: &mut Io) -> Result<(), String> {
    systemctl::stop(MATT_BOARD_UNIT).map_err(exec)?;
    io.out(&format!("stopped {MATT_BOARD_UNIT}"));
    systemctl::disable(MATT_BOARD_UNIT).map_err(exec)?;
    io.out(&format!("disabled {MATT_BOARD_UNIT}"));
    Ok(())
}

// --- move-state: matt-board's state and config moved, once -------------------

/// Each of matt-board's directories, where it is and where it moves.
fn moves(instance: &Instance) -> [(PathBuf, PathBuf); 2] {
    [
        (
            instance.matt_board_original_state_dir(),
            instance.matt_board_moved_state_dir(),
        ),
        (
            instance.matt_board_original_config_dir(),
            instance.matt_board_moved_config_dir(),
        ),
    ]
}

/// Where one of matt-board's directories stands.
enum Standing {
    /// Still where matt-board kept it.
    Pending,
    /// Moved.
    Moved,
    /// Neither here nor there: matt-board never had it.
    Absent,
}

/// Each directory's standing; both places taken is the one-line error that
/// names what to remove by hand (a `matt-board` still running re-creates
/// its state).
fn standings(instance: &Instance) -> Result<Vec<(PathBuf, PathBuf, Standing)>, String> {
    let mut out = Vec::new();
    for (from, to) in moves(instance) {
        let standing = match (present(&from)?, present(&to)?) {
            (true, true) => {
                return Err(format!(
                    "both {} and {} exist; remove one by hand",
                    from.display(),
                    to.display()
                ));
            }
            (true, false) => Standing::Pending,
            (false, true) => Standing::Moved,
            (false, false) => Standing::Absent,
        };
        out.push((from, to, standing));
    }
    Ok(out)
}

/// Every directory moved, matt-board's state among them, and nothing left
/// where matt-board kept it.
fn move_state_done(io: &Io) -> Result<bool, String> {
    let standings = standings(&instance(io)?)?;
    let state_moved = matches!(standings.first(), Some((_, _, Standing::Moved)));
    Ok(state_moved
        && standings
            .iter()
            .all(|(_, _, standing)| !matches!(standing, Standing::Pending)))
}

/// Each directory still where matt-board kept it renamed into Agent Flow's,
/// once every source and target is checked: a target already there refuses
/// the whole step before anything moves.
fn move_state_run(io: &mut Io) -> Result<(), String> {
    let standings = standings(&instance(io)?)?;
    if let Some((from, _, Standing::Absent)) = standings.first() {
        return Err(format!("no matt-board state at {}", from.display()));
    }
    for (from, to, standing) in &standings {
        if let Standing::Pending = standing {
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
            }
            std::fs::rename(from, to).map_err(|err| {
                format!("cannot move {} to {}: {err}", from.display(), to.display())
            })?;
            io.out(&format!("moved {} to {}", from.display(), to.display()));
        }
    }
    Ok(())
}

// --- legacy: every moved effort reads as a Legacy effort ---------------------

/// What the store's Legacy reader finds in the moved state: the ids it
/// lists, and those that do not read as a Legacy effort. `None` before
/// `move-state` has moved anything.
fn moved_read(instance: &Instance) -> Option<(usize, Vec<String>)> {
    if instance.matt_board_state_dir() != instance.matt_board_moved_state_dir() {
        return None;
    }
    let ids = legacy_ids(instance);
    let broken = ids
        .iter()
        .filter_map(|effort| match settled_row(instance, effort) {
            Some(Err(broken)) => Some(broken.effort.to_string()),
            Some(Ok(model)) if !model.flags.legacy => Some(effort.to_string()),
            _ => None,
        })
        .collect();
    Some((ids.len(), broken))
}

/// The moved state holds efforts, and every one the store lists reads as a
/// Legacy effort, Finished or Abandoned for good. The read is the store's;
/// reading nothing is never done.
fn legacy_done(io: &Io) -> Result<bool, String> {
    Ok(matches!(moved_read(&instance(io)?), Some((read, broken)) if read > 0 && broken.is_empty()))
}

/// Nothing to write: names what does not read, so `remove-old` never runs
/// while some history cannot be read.
fn legacy_run(io: &mut Io) -> Result<(), String> {
    let instance = instance(io)?;
    match moved_read(&instance) {
        None | Some((0, _)) => Err(format!(
            "no matt-board effort to read in {}",
            instance.matt_board_moved_state_dir().display()
        )),
        Some((_, broken)) => match broken.len() {
            0 => Ok(()),
            1 => Err(format!(
                "1 moved effort does not read: {}",
                broken.join(", ")
            )),
            n => Err(format!(
                "{n} moved efforts do not read: {}",
                broken.join(", ")
            )),
        },
    }
}

// --- remove-old: the old builds, the unit file, the shim, the skills, the Mod

/// Everything `remove-old` removes from the disk.
fn old_paths(instance: &Instance) -> Vec<PathBuf> {
    let mut paths = vec![
        instance.matt_board_install_dir(),
        instance.matt_board_unit_file(),
        instance.matt_board_shim(),
    ];
    for skills in [instance.claude_skills_dir(), instance.codex_skills_dir()] {
        paths.extend(MATT_BOARD_SKILLS.iter().map(|skill| skills.join(skill)));
    }
    paths
}

/// Whether one folder of `CLAUDE_CODE_PLUGIN_DIRS` is the Mod folder.
fn names_mod(dir: &str, mod_dir: &Path) -> bool {
    Path::new(dir.trim().trim_end_matches('/')) == mod_dir
}

/// The text `settings.json` takes once the Mod folder is out of
/// `CLAUDE_CODE_PLUGIN_DIRS`, the key dropped when the Mod was its only
/// folder; `None` when it does not name it (or there is no file). A text
/// edit of that one member, so the file keeps its own layout, refused unless
/// the edited file parses to the same settings with only that changed.
fn settings_without_mod(instance: &Instance) -> Result<Option<String>, String> {
    let file = instance.claude_settings();
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(format!("cannot read {}: {err}", file.display())),
    };
    let unreadable = |err: serde_json::Error| format!("cannot read {}: {err}", file.display());
    let settings: Value = serde_json::from_str(&text).map_err(unreadable)?;
    let Some(dirs) = settings
        .get("env")
        .and_then(|env| env.get(PLUGIN_DIRS))
        .and_then(Value::as_str)
    else {
        return Ok(None);
    };
    let mod_dir = instance.matt_board_mod_dir();
    if !dirs.split(':').any(|dir| names_mod(dir, &mod_dir)) {
        return Ok(None);
    }
    let kept = dirs
        .split(':')
        .filter(|dir| !names_mod(dir, &mod_dir))
        .collect::<Vec<_>>()
        .join(":");
    let mut expected = settings.clone();
    if let Some(env) = expected.get_mut("env").and_then(Value::as_object_mut) {
        if kept.is_empty() {
            env.remove(PLUGIN_DIRS);
        } else {
            env.insert(PLUGIN_DIRS.to_owned(), Value::String(kept.clone()));
        }
    }
    let edited = if kept.is_empty() {
        drop_member(&text, dirs)
    } else {
        replace_value(&text, dirs, &kept)
    };
    match edited {
        Some(edited) if serde_json::from_str::<Value>(&edited).is_ok_and(|v| v == expected) => {
            Ok(Some(edited))
        }
        _ => Err(format!(
            "cannot edit {}: take {} out of env.{PLUGIN_DIRS} by hand",
            file.display(),
            mod_dir.display()
        )),
    }
}

/// A string as JSON writes it.
fn quoted(text: &str) -> String {
    Value::String(text.to_owned()).to_string()
}

/// `"CLAUDE_CODE_PLUGIN_DIRS": "<dirs>"` in `text`: where the member starts
/// and ends, when it is written exactly once in that form.
fn member_span(text: &str, dirs: &str) -> Option<(usize, usize)> {
    let key = quoted(PLUGIN_DIRS);
    let value = quoted(dirs);
    let mut found = None;
    for (start, _) in text.match_indices(&key) {
        let rest = text.get(start + key.len()..)?;
        let after_ws = rest.trim_start();
        let Some(after_colon) = after_ws.strip_prefix(':') else {
            continue;
        };
        let after_colon_ws = after_colon.trim_start();
        if after_colon_ws.starts_with(&value) {
            if found.is_some() {
                return None;
            }
            let end = text.len() - after_colon_ws.len() + value.len();
            found = Some((start, end));
        }
    }
    found
}

/// `text` with the member's value replaced by `kept`.
fn replace_value(text: &str, dirs: &str, kept: &str) -> Option<String> {
    let (start, end) = member_span(text, dirs)?;
    let member = text.get(start..end)?;
    let value_at = start + member.rfind(&quoted(dirs))?;
    Some(format!(
        "{}{}{}",
        text.get(..value_at)?,
        quoted(kept),
        text.get(end..)?
    ))
}

/// `text` without the member: with the comma after it and the space up to
/// the next member, or, when it is the last, with the comma before it.
fn drop_member(text: &str, dirs: &str) -> Option<String> {
    let (start, end) = member_span(text, dirs)?;
    let after = text.get(end..)?;
    let after_ws = after.trim_start();
    if let Some(next) = after_ws.strip_prefix(',') {
        let next_at = text.len() - next.trim_start().len();
        return Some(format!("{}{}", text.get(..start)?, text.get(next_at..)?));
    }
    let before = text.get(..start)?.trim_end();
    match before.strip_suffix(',') {
        Some(head) => Some(format!("{head}{}", text.get(end..)?)),
        None => Some(format!("{}{}", before, text.get(end..)?)),
    }
}

/// Every old path is gone, the user manager no longer loads the unit, and
/// `CLAUDE_CODE_PLUGIN_DIRS` no longer names the Mod folder.
fn remove_old_done(io: &Io) -> Result<bool, String> {
    let instance = instance(io)?;
    for path in old_paths(&instance) {
        if present(&path)? {
            return Ok(false);
        }
    }
    if settings_without_mod(&instance)?.is_some() {
        return Ok(false);
    }
    Ok(systemctl::load_state(MATT_BOARD_UNIT).map_err(exec)? == "not-found")
}

/// Takes the Mod folder out of `CLAUDE_CODE_PLUGIN_DIRS` first, so no
/// setting ever names a folder that is gone; then removes each old path and
/// reloads the user manager so it forgets the unit.
fn remove_old_run(io: &mut Io) -> Result<(), String> {
    let instance = instance(io)?;
    if let Some(edited) = settings_without_mod(&instance)? {
        let file = instance.claude_settings();
        // Written in place: profiles may share the file's inode.
        std::fs::write(&file, edited)
            .map_err(|err| format!("cannot write {}: {err}", file.display()))?;
        io.out(&format!(
            "took {} out of env.{PLUGIN_DIRS} in {}",
            instance.matt_board_mod_dir().display(),
            file.display()
        ));
    }
    for path in old_paths(&instance) {
        remove(io, &path)?;
    }
    if systemctl::load_state(MATT_BOARD_UNIT).map_err(exec)? != "not-found" {
        systemctl::daemon_reload().map_err(exec)?;
        io.out("reloaded the user manager");
    }
    Ok(())
}

// --- stop-board: svc:board no longer served, the Mac's redirect agent gone -

/// The redirect agent's launchd service target on the Mac, `gui/<uid>/<label>`.
fn redirect_target(host: &str) -> Result<String, String> {
    let uid = ssh::uid(host).map_err(exec)?;
    Ok(format!("gui/{uid}/{REDIRECT_AGENT}"))
}

/// What the box still serves for matt-board: `svc:board`, and each node
/// port of [`MATT_BOARD_NODE_SERVES`] whose handler proxies to matt-board's
/// loopback port (a handler pointing anywhere else is left alone).
struct BoxServes {
    service: bool,
    node_ports: Vec<(u16, String)>,
}

fn box_serves() -> Result<BoxServes, String> {
    let status = tailscale::serve_status().map_err(exec)?;
    let node_ports = MATT_BOARD_NODE_SERVES
        .iter()
        .filter_map(|&(port, board_port)| {
            let proxy = status.node_proxy(port)?;
            let bare = proxy.trim_end_matches('/');
            [
                format!("http://127.0.0.1:{board_port}"),
                format!("http://localhost:{board_port}"),
            ]
            .contains(&bare.to_owned())
            .then(|| (port, proxy.to_owned()))
        })
        .collect();
    Ok(BoxServes {
        service: status.serves(BOARD_SERVICE),
        node_ports,
    })
}

fn stop_board_done(io: &Io) -> Result<bool, String> {
    let serves = box_serves()?;
    if serves.service || !serves.node_ports.is_empty() {
        return Ok(false);
    }
    let instance = instance(io)?;
    let host = instance.mac_host();
    let target = redirect_target(host)?;
    Ok(!ssh::agent_loaded(host, &target).map_err(exec)?
        && !ssh::exists(host, REDIRECT_PLIST).map_err(exec)?)
}

fn stop_board_run(io: &mut Io) -> Result<(), String> {
    let serves = box_serves()?;
    if serves.service {
        tailscale::clear_service(BOARD_SERVICE).map_err(exec)?;
        io.out(&format!("stopped serving {BOARD_SERVICE}"));
    }
    for (port, proxy) in serves.node_ports {
        tailscale::serve_off(port).map_err(exec)?;
        io.out(&format!("stopped serving :{port} ({proxy})"));
    }
    let instance = instance(io)?;
    let host = instance.mac_host();
    let target = redirect_target(host)?;
    if ssh::agent_loaded(host, &target).map_err(exec)? {
        ssh::bootout(host, &target).map_err(exec)?;
        io.out(&format!("booted out {target} on {host}"));
    }
    if ssh::exists(host, REDIRECT_PLIST).map_err(exec)? {
        ssh::remove_file(host, REDIRECT_PLIST).map_err(exec)?;
        io.out(&format!("removed {REDIRECT_PLIST} on {host}"));
    }
    Ok(())
}

// --- archive-repo: the matt-board repo archived on GitHub ---------------------

fn archive_repo_done(_io: &Io) -> Result<bool, String> {
    gh::is_archived(MATT_BOARD_REPO).map_err(exec)
}

/// Refused while an `INDEX*.md` notebook at the checkout's root is
/// untracked, ignored, dirty or unpushed: an archived repo cannot take it
/// afterwards. With none there, it archives.
fn archive_repo_run(io: &mut Io) -> Result<(), String> {
    let instance = instance(io)?;
    let repo = instance.matt_board_repo();
    let notebooks = git::index_notebooks(repo).map_err(exec)?;
    let unsettled = if notebooks.unpushed {
        notebooks.names
    } else {
        notebooks.unsettled
    };
    if !unsettled.is_empty() {
        return Err(format!(
            "commit and push {} in {} first",
            unsettled.join(", "),
            repo.display()
        ));
    }
    gh::archive(MATT_BOARD_REPO).map_err(exec)?;
    io.out(&format!("archived {MATT_BOARD_REPO}"));
    Ok(())
}
