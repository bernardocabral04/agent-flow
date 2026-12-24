//! `agent-flow room --effort <effort> --room <NN> create|patch|pending …`
//!
//! A room's only way to write its own Record (ADR 0003, 0013), as writer
//! `room:<NN>`:
//! - `create`, the room's first act on every launch and re-launch: starts
//!   its Record, or stamps the re-launched room's new thread and keeps every
//!   Card. It stamps the room's address from `T3CODE_THREAD_ID` (and
//!   `CLAUDE_CODE_SESSION_ID` on Claude, ADR 0030), refusing "run it from a
//!   T3 thread" without it, records the room's provider and model, and prints
//!   the room's Board link, `<page origin>/e/<Environment>/<effort>/rooms/<NN>`.
//! - `patch`: a JSON patch on stdin (a quoted here-document) or from
//!   `--file`, merged by the patch rules (`PATCH_RULES`). The command stamps
//!   every time: a patch carrying one (`at`, `since`, `versionAt`) is refused
//!   with where it sits. Prints `patched room <NN>`.
//! - `pending`: every Send above the Record's handled mark, in number order,
//!   each its head (`words::send_head`, `SEND N · from Bernardo on the Board
//!   · created by agent-flow`), ` · ` and its body (`fold_room::send_body_for`):
//!   the text delivery dispatches (ADR 0009: one formatter), a blank line
//!   between two; `no Sends above handled <n>` when there is none. What it
//!   prints is what the room applies; a message headed `SEND N ·` or
//!   `PENDING NN` only makes the room run it. It reads the room's Record from
//!   the live room (`live_room`) and its Sends from its Send log, and writes
//!   nothing.
//!
//! `create` and `patch` write only through `append_room_write` (VRB-7): a
//! refusal is its one line and leaves every journal unchanged. The store
//! checks the effort's Environment (ADR 0031), the thread (a patch from any
//! thread but the Record's is refused), and the files the Record names (a
//! RESOLVED file and an ADR in the effort's repo, a Prototype file in its
//! scratch dir).
//!
//! ADRs 0003, 0005, 0009, 0013, 0030, 0031.

use std::io::Read as _;

use agent_flow_compiler::compile::CompileError;
use agent_flow_compiler::fold_room::{pending_sends, room_ticket, send_body_for};
use agent_flow_schema::error::Reason;
use agent_flow_schema::journal::RecordAddress;
use agent_flow_schema::room_record::{RoomCreateOp, RoomOp, RoomPatch, RoomPatchOp};
use agent_flow_schema::vocab::{
    AbsPath, EffortId, ModelId, Provider, RoomKind, RoomName, RoomNumber, RoomType, TicketId,
};
use agent_flow_schema::words::{HEAD_SEPARATOR, send_head};
use agent_flow_store::instance::Instance;
use agent_flow_store::journal_write::{AppendRefused, append_room_write};
use agent_flow_store::live::{LiveRefused, live_room};
use agent_flow_store::send_log::read_send_log;
use serde_json::Value;

use crate::io::{Exit, Io};
use crate::refusal::{Failer, failer};
use crate::verbs::open::thread_address;
use crate::verbs::{agent_model, vocab};

/// A command line the docs print, parsed before it prints (VRB-9). Each
/// subcommand's own example is its `ROOM_EXAMPLES` entry in `docs.rs`.
pub const EXAMPLE: &str = "room --effort acme-2026-12-12 --room 04 pending";

/// The effort, the room, and what it does.
#[derive(Debug, clap::Args)]
pub struct Args {
    /// The effort the room belongs to.
    #[arg(long)]
    pub effort: EffortId,
    /// The room's number, its decision ticket's (04).
    #[arg(long, value_name = "NN")]
    pub room: RoomNumber,
    /// What the room does.
    #[command(subcommand)]
    pub action: RoomVerb,
}

/// The room's subcommands, in the order the docs print them.
#[derive(Debug, clap::Subcommand)]
pub enum RoomVerb {
    /// The room's first act on every launch and re-launch: starts its Record, or stamps its new thread and keeps every Card; prints the room's Board link.
    Create(CreateArgs),
    /// Applies a patch, JSON on stdin or from --file, to the room's Record.
    Patch(PatchArgs),
    /// Prints every Send above the handled mark, as the Board delivers it: what the room applies.
    Pending,
}

/// `create --name <name> --kind <kind> [--type <type>] --resolved <path> --provider <p> --model <m>`.
#[derive(Debug, clap::Args)]
pub struct CreateArgs {
    /// The room's name (Room-04-Layout): letters, digits and '-', at most 64.
    #[arg(long)]
    pub name: RoomName,
    /// grilling or prototype.
    #[arg(long, value_parser = vocab::<RoomKind>())]
    pub kind: RoomKind,
    /// domain, technical or experience; a create without it keeps the room's type.
    #[arg(long = "type", value_parser = vocab::<RoomType>(), value_name = "TYPE")]
    pub room_type: Option<RoomType>,
    /// The room's RESOLVED file, an absolute path.
    #[arg(long, value_name = "PATH")]
    pub resolved: AbsPath,
    /// Whose model runs the room (with --model).
    #[arg(long, value_parser = vocab::<Provider>(), requires = "model")]
    pub provider: Option<Provider>,
    /// The room's model, as its provider names it (with --provider).
    #[arg(long, requires = "provider")]
    pub model: Option<ModelId>,
}

/// `patch [--file <path>]`.
#[derive(Debug, clap::Args)]
pub struct PatchArgs {
    /// The patch's file, an absolute path; without it the patch comes on stdin.
    #[arg(long, value_name = "PATH")]
    pub file: Option<AbsPath>,
}

impl CreateArgs {
    /// The op, with what the command adds: the room's own decision ticket and
    /// the address it stamps.
    pub fn op(self, ticket: TicketId, address: RecordAddress) -> RoomCreateOp {
        RoomCreateOp {
            address: Some(address),
            agent: agent_model(self.provider, self.model),
            ticket,
            name: self.name,
            kind: self.kind,
            room_type: self.room_type,
            resolved_path: self.resolved,
        }
    }
}

/// The keys that hold a time in a Record: only the command stamps them.
const TIME_KEYS: [&str; 3] = ["at", "since", "versionAt"];

/// Writes or reads the room's Record.
pub fn run(args: Args, io: &mut Io) -> Exit {
    let Args {
        effort,
        room,
        action,
    } = args;
    match action {
        RoomVerb::Create(create) => run_create(&effort, &room, create, io),
        RoomVerb::Patch(patch) => run_patch(&effort, &room, &patch, io),
        RoomVerb::Pending => run_pending(&effort, &room, io),
    }
}

/// `create`: appends the op and prints the room's Board link.
fn run_create(effort: &EffortId, room: &RoomNumber, create: CreateArgs, io: &mut Io) -> Exit {
    let fail = failer(io, "room create");
    let address = match thread_address(&io.env) {
        Ok(address) => address,
        Err(reason) => return fail.fail(reason),
    };
    let instance = match instance(io, &fail) {
        Ok(instance) => instance,
        Err(exit) => return exit,
    };
    // VRB-5: the Environment id unreadable is exit 2, as for `open`.
    let environment = match instance.environment_id() {
        Ok(environment) => environment,
        Err(err) => return fail.code(Exit::USAGE).fail(err),
    };
    let op = RoomOp::Create(create.op(room_ticket(room), address));
    let link = format!(
        "{}/e/{environment}/{effort}/rooms/{room}",
        instance.page_origin()
    );
    append(&instance, effort, room, op, &fail, io, &link)
}

/// `patch`: reads the patch, appends it, and prints `patched room <NN>`.
fn run_patch(effort: &EffortId, room: &RoomNumber, args: &PatchArgs, io: &mut Io) -> Exit {
    let fail = failer(io, "room patch");
    let text = match &args.file {
        Some(path) => match std::fs::read(path.as_str()) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(err) => return fail.fail(format!("cannot read {path}: {}", err.kind())),
        },
        None => {
            let mut text = String::new();
            if let Err(err) = io.stdin().read_to_string(&mut text) {
                return fail.fail(format!("cannot read stdin: {err}"));
            }
            text
        }
    };
    let patch = match parse_patch(&text, args.file.is_some()) {
        Ok(patch) => patch,
        Err(reason) => return fail.fail(reason),
    };
    let address = match thread_address(&io.env) {
        Ok(address) => address,
        Err(reason) => return fail.fail(reason),
    };
    let instance = match instance(io, &fail) {
        Ok(instance) => instance,
        Err(exit) => return exit,
    };
    let op = RoomOp::Patch(RoomPatchOp {
        address: Some(address),
        patch,
    });
    append(
        &instance,
        effort,
        room,
        op,
        &fail,
        io,
        &format!("patched room {room}"),
    )
}

/// The `Instance`, or the failure's exit: an instance refused is exit 2 (VRB-5).
fn instance(io: &mut Io, fail: &Failer) -> Result<Instance, Exit> {
    io.instance()
        .cloned()
        .map_err(|err| fail.clone().code(Exit::USAGE).fail(err))
}

/// Appends `op` through `append_room_write` (VRB-7) and prints `done`, or
/// fails with the refusal's one line: exit 2 for the `Instance`'s clock or
/// paths (VRB-5), else 1.
fn append(
    instance: &Instance,
    effort: &EffortId,
    room: &RoomNumber,
    op: RoomOp,
    fail: &Failer,
    io: &mut Io,
    done: &str,
) -> Exit {
    match append_room_write(instance, effort, room, op) {
        Ok(_) => {
            io.out(done);
            Exit::OK
        }
        Err(AppendRefused::Instance(err)) => fail.clone().code(Exit::USAGE).fail(err),
        Err(refused) => fail.fail(refused),
    }
}

/// The patch as the room wrote it, or the one line refusing it: not JSON, a
/// time anywhere in it, or a value the patch grammar does not take (serde's
/// line, its values taken out, RS-11).
fn parse_patch(text: &str, from_file: bool) -> Result<RoomPatch, String> {
    let source = if from_file { "in --file" } else { "on stdin" };
    if text.trim().is_empty() {
        return Err(format!(
            "the patch: nothing {source}; give it as JSON in a quoted here-document"
        ));
    }
    let value: Value = serde_json::from_str(text).map_err(|err| {
        format!(
            "the patch {source} is not JSON: {}",
            Reason::from_serde(&err)
        )
    })?;
    if let Some(path) = time_in(&value) {
        return Err(format!(
            "never pass a time ({path}): the command stamps every write"
        ));
    }
    serde_json::from_value(value).map_err(|err| format!("the patch: {}", Reason::from_serde(&err)))
}

/// Where a time sits in the patch (`cards.0.thread.0.at`), or `None`.
fn time_in(value: &Value) -> Option<String> {
    match value {
        Value::Array(items) => items
            .iter()
            .enumerate()
            .find_map(|(i, item)| time_in(item).map(|path| format!("{i}.{path}"))),
        Value::Object(map) => map.iter().find_map(|(key, item)| {
            if TIME_KEYS.contains(&key.as_str()) {
                Some(key.clone())
            } else {
                time_in(item).map(|path| format!("{key}.{path}"))
            }
        }),
        _ => None,
    }
}

/// `pending`: prints every Send above the Record's handled mark. The room's
/// Record comes from the live room (VRB-13), its Sends from its Send log.
fn run_pending(effort: &EffortId, room: &RoomNumber, io: &mut Io) -> Exit {
    let fail = failer(io, "room pending");
    let instance = match instance(io, &fail) {
        Ok(instance) => instance,
        Err(exit) => return exit,
    };
    let view = match live_room(&instance, effort, room, None, &[]) {
        Ok(view) => view,
        Err(LiveRefused::Compile(CompileError::NoRoom { .. })) => {
            return fail.fail(no_record(room));
        }
        Err(LiveRefused::Instance(err)) => return fail.code(Exit::USAGE).fail(err),
        Err(refused) => return fail.fail(refused),
    };
    let Some(record) = view.record else {
        return fail.fail(no_record(room));
    };
    let log = match read_send_log(&instance, effort, room) {
        Ok(log) => log,
        Err(err) => return fail.code(Exit::USAGE).fail(err),
    };
    let pending = pending_sends(&log, record.handled);
    if pending.is_empty() {
        io.out(&format!("no Sends above handled {}", record.handled));
        return Exit::OK;
    }
    for (i, send) in pending.iter().enumerate() {
        if i > 0 {
            io.out("");
        }
        let text = [
            send_head(send.n.get()),
            send_body_for(send.at, &send.actions, Some(&record)),
        ]
        .join(HEAD_SEPARATOR);
        for line in text.split('\n') {
            io.out(line);
        }
    }
    Exit::OK
}

/// The refusal of a room with no Record.
fn no_record(room: &RoomNumber) -> String {
    format!("room {room} has no Record yet: its first write is room create")
}
