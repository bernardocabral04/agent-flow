//! `agent-flow harness verify <harness>`
//!
//! The Harness verification (HRN-3, HRN-4; ADR 0027, 0040), with a result
//! code. A maintainer runs it after an upgrade, never init. Every T3 call
//! goes through the daemon's operate requests on its local socket (RCH-9):
//!
//! 1. `check`: the daemon answers, and the T3 version its reach reads.
//! 2. `create` a thread on the harness under test (`--instance`, `--model`)
//!    whose first message, headed `VERIFY · …` by the daemon, asks it to
//!    reply `READY` and wait; the verb reads it until that turn ended.
//! 3. `dispatch` the verification prompt (headed `VERIFY · …` by the
//!    daemon): each step of [`STEPS`] for this Harness, which makes that
//!    thread itself call `delegate_task` and `t3_thread_send` (only a thread
//!    may call `delegate_task`, ADR 0027), then report one line per step,
//!    `CAP-<n> pass|fail <evidence>`, a `VERSION <harness version>` line and
//!    `VERIFY DONE`.
//! 4. `read` the thread until it says `VERIFY DONE` and its turn ended, at
//!    most [`TURN_WAIT`]; the daemon logs each `delegate_task` child it
//!    reads there as derived from the thread.
//! 5. `archive` every child, then the thread, whatever the outcome.
//!
//! **The outcome** of each step is read from the thread's messages (the
//! Harness files' Capabilities section says the same). The verb decides
//! CAP-6 and CAP-7 on what the run itself observed alone: CAP-6 is every
//! operate request of the run answered on the daemon's token, CAP-7 the
//! dispatched prompt stored as the user's message with no sender thread
//! (so T3 adds no note). CAP-1 also needs the read to show the thread on
//! the Harness's instance, and CAP-5 the daemon's version to equal this
//! binary's (`BUILD_VERSION`); there a failing observed check fails the
//! step whatever the thread says. Every other step is the thread's own
//! `CAP-<n> pass|fail` line; a step it reports no line for fails. The line
//! reads through markdown and punctuation around the id and the verdict
//! word, in any case (`**CAP-1** pass:`), but no other word (ticket 105).
//!
//! **The thread's instance and model** are `--instance` and `--model`, both
//! required: no Pool or model is named in code. clap refuses an instance of
//! another Harness (VRB-4).
//!
//! **The other provider's instance**, where CAP-8's child and CAP-10's
//! Reviewer run, is `--instance` with its driver prefix swapped
//! (`claude-basalticware` ↔ `codex-basalticware`), or `--other-instance`
//! when given (ticket 109). An `--instance` without a `claude-` or `codex-`
//! prefix has nothing to swap, so it needs the flag; an `--other-instance`
//! of the Harness under test is refused as `--instance` is.
//!
//! It prints one `pass|fail <ID> <evidence>` line per step, in [`STEPS`]
//! order (the Harness file's capability IDs, HRN-4), and writes the result
//! through store in the state directory, where the missing-capability
//! Banner and Harness unverified read it: the harness version the thread
//! reported, the T3 version, whether every required step passed, and the
//! optional ones missing. 0 every required capability passed, 1 one
//! failed, 2 it could not run in full (nothing is written then); every
//! failure exits 2.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use agent_flow_compiler::compile::HarnessResult;
use agent_flow_schema::model::{CapabilityId, MissingCapability};
use agent_flow_schema::socket::{
    CheckAnswer, CreateThreadRequest, InstanceId, MessageAuthor, OperateRequest, SocketAnswer,
    SocketRequest, ThreadMessage, ThreadRead,
};
use agent_flow_schema::version::BUILD_VERSION;
use agent_flow_schema::vocab::{AbsPath, Harness, Line, ModelId, OperateCaller, ThreadId};
use agent_flow_store::harness_result::write_harness_result;
use agent_flow_store::instance::Instance;

use crate::daemon_client::{self, AskError};
use crate::io::{Exit, Io};
use crate::refusal::failer;
use crate::verbs::start::{self, HarnessInstance, harness_instance, instance_harness};
use crate::verbs::vocab;

/// A command line the docs print, parsed before it prints (VRB-9).
pub const EXAMPLE: &str =
    "harness verify claude-t3 --instance claude-main --model claude-haiku-5-5";

/// How long one operate request may take: T3's own request timeout, and a
/// project's creation before a launch.
pub const ANSWER_WAIT: Duration = start::ANSWER_WAIT;

/// How long the thread may take over one turn of the verification: CAP-9's
/// child alone runs a minute, and the children's replies wake it again.
pub const TURN_WAIT: Duration = Duration::from_secs(20 * 60);

/// How often the verb reads the thread while it works.
pub const READ_EVERY: Duration = Duration::from_secs(5);

/// The line the thread ends its report with.
pub const DONE: &str = "VERIFY DONE";

/// The longest evidence a line prints, in characters.
pub const EVIDENCE_MAX: usize = 200;

/// What `harness` does.
#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    pub action: HarnessVerb,
}

/// The `harness` subcommands.
#[derive(Debug, clap::Subcommand)]
pub enum HarnessVerb {
    /// Verifies the Harness's capabilities against the live T3, with a result code.
    Verify {
        /// The Harness, and the instance and model its thread runs on.
        #[command(flatten)]
        target: Target,
    },
}

/// One step of the verification: a capability of the Harness file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// Its id in both Harness files' Capabilities table.
    pub id: &'static str,
    /// The capability, in the files' words.
    pub capability: &'static str,
    /// Whether it is required.
    pub required: bool,
    /// What is lost without it, for the missing-capability Banner.
    pub lost: &'static str,
}

/// The verification's step table: equal to each Harness file's `CAP-<n>`
/// IDs, their capability and their Required column (HRN-4; Seam 1's
/// `harness.rs` holds the files to it).
pub const STEPS: [Step; 10] = [
    Step {
        id: "CAP-1",
        capability: "The T3 server runs, and main is a T3 thread.",
        required: true,
        lost: "main cannot run in T3",
    },
    Step {
        id: "CAP-2",
        capability: "Sub-sessions work both ways by thread id.",
        required: true,
        lost: "rooms, Orchs, lanes and Reviewers cannot run",
    },
    Step {
        id: "CAP-3",
        capability: "The plugin's skills, the gates reference and the Vendored skills load.",
        required: true,
        lost: "the Role skills cannot load",
    },
    Step {
        id: "CAP-4",
        capability: "A shell with git and the command, and a runtime that never prompts.",
        required: true,
        lost: "a thread may stop on a prompt nobody watches",
    },
    Step {
        id: "CAP-5",
        capability: "The daemon answers at the plugin's version.",
        required: true,
        lost: "the verbs and the daemon disagree",
    },
    Step {
        id: "CAP-6",
        capability: "The T3 WebSocket RPC answers on the daemon's token.",
        required: true,
        lost: "the Board cannot reach T3",
    },
    Step {
        id: "CAP-7",
        capability: "A dispatched message reaches the model with no T3 prefix.",
        required: true,
        lost: "the Board's messages reach the model as another thread's",
    },
    Step {
        id: "CAP-8",
        capability: "Sub-sessions on another provider.",
        required: false,
        lost: "lanes and Reviewers run on this provider only",
    },
    Step {
        id: "CAP-9",
        capability: "Steering a running Sub-session.",
        required: false,
        lost: "a message to a running Sub-session waits for its turn to end",
    },
    Step {
        id: "CAP-10",
        capability: "Review on another provider.",
        required: false,
        lost: "review runs on the same provider",
    },
];

/// Verifies the Harness.
pub fn run(args: Args, io: &mut Io) -> Exit {
    let HarnessVerb::Verify { target } = args.action;
    let harness = target.harness;
    let fail = failer(io, "harness verify").code(Exit(2));
    let instance = match io.instance() {
        Ok(instance) => instance.clone(),
        Err(err) => return fail.fail(err),
    };
    let repo = match AbsPath::try_from(repo_of(&io.cwd).display().to_string()) {
        Ok(repo) => repo,
        Err(err) => return fail.fail(format!("the repo's path: {err}")),
    };
    let check = match ask(&instance, SocketRequest::Check) {
        Ok(SocketAnswer::Check { check }) => check,
        Ok(_) => return fail.fail("the daemon's answer is not one to this request"),
        Err(err) => return fail.fail(err),
    };
    if !check.t3_answers {
        return fail.fail("the daemon's T3 reach does not answer on its token");
    }
    // The result names the T3 version it passed on: no version, no run.
    let Some(t3_version) = check.t3_version.clone() else {
        return fail.fail("the daemon's T3 reach reads no T3 version; nothing was run");
    };
    let mut run = Run::new(&instance, target, repo);
    let observed = run.verify();
    let archived = run.archive_all();
    let observed = match observed {
        Ok(observed) => observed,
        Err(line) => return fail.fail(line),
    };
    let verdicts = decide(harness, &check, &run, &observed, archived.is_ok());
    for verdict in &verdicts {
        let word = if verdict.pass { "pass" } else { "fail" };
        io.out(&format!("{word} {} {}", verdict.step.id, verdict.evidence));
    }
    if let Err(line) = archived {
        return fail.fail(line);
    }
    let passed = verdicts.iter().all(|v| v.pass || !v.step.required);
    let result = match result_of(
        &instance,
        harness,
        &t3_version,
        &observed,
        &verdicts,
        passed,
    ) {
        Ok(result) => result,
        Err(line) => return fail.fail(line),
    };
    if let Err(err) = write_harness_result(&instance, &result) {
        return fail.fail(format!("the result was not written: {err}"));
    }
    if passed { Exit::OK } else { Exit::FAILED }
}

/// The Harness under test and the provider instance and model its thread
/// runs on: `<harness> --instance <instance> --model <model>`, both flags
/// required (no Pool or model is named in code), and the other provider's
/// instance (`--other-instance`, else derived). clap builds it through
/// [`Target::new`], so an instance of another Harness is a usage error
/// (VRB-4).
#[derive(Debug, Clone)]
pub struct Target {
    harness: Harness,
    instance: InstanceId,
    other: InstanceId,
    model: ModelId,
}

/// Why clap refuses a [`Target`].
#[derive(Debug, PartialEq, Eq)]
enum Refused {
    /// The flag's instance runs another Harness than the one it serves.
    Conflict {
        flag: &'static str,
        instance: InstanceId,
        harness: Harness,
    },
    /// `--instance` has no driver prefix to swap, and no `--other-instance`.
    NoSwap(InstanceId),
}

impl Target {
    /// The target, when `--instance` runs the Harness and the other
    /// instance runs the other one; otherwise why not.
    fn new(
        harness: Harness,
        instance: HarnessInstance,
        other: Option<HarnessInstance>,
        model: ModelId,
    ) -> Result<Target, Refused> {
        if instance.harness != harness {
            return Err(Refused::Conflict {
                flag: INSTANCE_ARG,
                instance: instance.instance,
                harness,
            });
        }
        let other = match other {
            Some(other) if other.harness == harness => {
                return Err(Refused::Conflict {
                    flag: OTHER_INSTANCE_ARG,
                    instance: other.instance,
                    harness,
                });
            }
            Some(other) => other.instance,
            None => {
                swapped(&instance.instance).ok_or(Refused::NoSwap(instance.instance.clone()))?
            }
        };
        Ok(Target {
            harness,
            instance: instance.instance,
            other,
            model,
        })
    }
}

/// The other provider's instance of the same Pool: `instance` with its
/// driver prefix swapped, `claude-<pool>` ↔ `codex-<pool>`; none when it
/// has neither prefix. Narrower than `start::instance_harness`, which also
/// reads `claude_<pool>` and `codex.<pool>` as a Harness's: those have no
/// one swap, so they take `--other-instance`.
fn swapped(instance: &InstanceId) -> Option<InstanceId> {
    let text = instance.as_str();
    let other = if let Some(pool) = text.strip_prefix("claude-") {
        format!("codex-{pool}")
    } else {
        format!("claude-{}", text.strip_prefix("codex-")?)
    };
    other.parse().ok()
}

const HARNESS_ARG: &str = "harness";
const INSTANCE_ARG: &str = "instance";
const OTHER_INSTANCE_ARG: &str = "other-instance";
const MODEL_ARG: &str = "model";

impl clap::Args for Target {
    fn augment_args(cmd: clap::Command) -> clap::Command {
        cmd.arg(
            clap::Arg::new(HARNESS_ARG)
                .value_name("HARNESS")
                .required(true)
                .value_parser(vocab::<Harness>())
                .help("claude-t3 or codex-t3."),
        )
        .arg(
            clap::Arg::new(INSTANCE_ARG)
                .long(INSTANCE_ARG)
                .value_name("INSTANCE")
                .required(true)
                .value_parser(harness_instance)
                .help("The T3 provider instance the thread runs on, of that Harness (claude-<pool>, codex-<pool>)."),
        )
        .arg(
            clap::Arg::new(OTHER_INSTANCE_ARG)
                .long(OTHER_INSTANCE_ARG)
                .value_name("INSTANCE")
                .value_parser(harness_instance)
                .help("The other provider's instance, where CAP-8's child and CAP-10's Reviewer run. Default: --instance with claude- and codex- swapped (claude-<pool> runs codex-<pool>); required when --instance has neither prefix."),
        )
        .arg(
            clap::Arg::new(MODEL_ARG)
                .long(MODEL_ARG)
                .value_name("MODEL")
                .required(true)
                .value_parser(|text: &str| text.parse::<ModelId>())
                .help("The thread's model, as its provider names it."),
        )
    }

    fn augment_args_for_update(cmd: clap::Command) -> clap::Command {
        Self::augment_args(cmd)
    }
}

impl clap::FromArgMatches for Target {
    fn from_arg_matches(matches: &clap::ArgMatches) -> Result<Self, clap::Error> {
        let missing = |what: &str| {
            clap::Error::raw(
                clap::error::ErrorKind::MissingRequiredArgument,
                format!("missing {what}"),
            )
        };
        let harness = *matches
            .get_one::<Harness>(HARNESS_ARG)
            .ok_or_else(|| missing("<HARNESS>"))?;
        let instance = matches
            .get_one::<HarnessInstance>(INSTANCE_ARG)
            .cloned()
            .ok_or_else(|| missing("--instance <INSTANCE>"))?;
        let model = matches
            .get_one::<ModelId>(MODEL_ARG)
            .cloned()
            .ok_or_else(|| missing("--model <MODEL>"))?;
        let other = matches
            .get_one::<HarnessInstance>(OTHER_INSTANCE_ARG)
            .cloned();
        Target::new(harness, instance, other, model).map_err(|refused| match refused {
            Refused::Conflict {
                flag,
                instance,
                harness,
            } => {
                let mut err = clap::Error::new(clap::error::ErrorKind::ArgumentConflict);
                err.insert(
                    clap::error::ContextKind::InvalidArg,
                    clap::error::ContextValue::String(format!("--{flag} {instance}")),
                );
                err.insert(
                    clap::error::ContextKind::PriorArg,
                    clap::error::ContextValue::String(harness_name(harness).to_owned()),
                );
                err
            }
            // One line, through refusal's rendered-message arm.
            Refused::NoSwap(instance) => clap::Error::raw(
                clap::error::ErrorKind::Format,
                format!(
                    "--{INSTANCE_ARG} {instance} has no claude- or codex- prefix to swap; name the other provider's instance with --{OTHER_INSTANCE_ARG}"
                ),
            ),
        })
    }

    fn update_from_arg_matches(&mut self, matches: &clap::ArgMatches) -> Result<(), clap::Error> {
        *self = Self::from_arg_matches(matches)?;
        Ok(())
    }
}

/// The Harness's name, as its file and the verb name it.
fn harness_name(harness: Harness) -> &'static str {
    harness.into()
}

/// The nearest folder holding `.git`, from `cwd` up, else `cwd`: the T3
/// project the thread runs in.
fn repo_of(cwd: &Path) -> PathBuf {
    start::repo_of(cwd).unwrap_or_else(|| cwd.to_path_buf())
}

/// One verification run: the threads it made, and what the daemon answered.
struct Run<'a> {
    instance: &'a Instance,
    target: Target,
    repo: AbsPath,
    nonce: String,
    /// The thread the run created, once it is.
    thread: Option<ThreadId>,
    /// Every child the thread's reads named.
    children: Vec<ThreadId>,
    /// Every operate request of the run, answered or not.
    requests: u32,
}

/// What the run read once the thread said it was done.
struct Observed {
    /// The thread's last read.
    read: ThreadRead,
    /// The prompt as the verb asked it dispatched.
    prompt: String,
}

impl<'a> Run<'a> {
    fn new(instance: &'a Instance, target: Target, repo: AbsPath) -> Run<'a> {
        let nonce = run_nonce(instance);
        Run {
            instance,
            target,
            repo,
            nonce,
            thread: None,
            children: Vec::new(),
            requests: 0,
        }
    }

    /// Steps 2 to 4: create, wait for `READY`, dispatch, read until done.
    fn verify(&mut self) -> Result<Observed, String> {
        let created = self.operate(OperateRequest::Create(CreateThreadRequest {
            caller: OperateCaller::HarnessVerify,
            repo: self.repo.clone(),
            instance: self.target.instance.clone(),
            model: self.target.model.clone(),
            first_message: format!(
                "harness verification {} of {}. Reply READY and end your turn: the steps come in the next message.",
                self.nonce,
                harness_name(self.target.harness)
            ),
        }))?;
        let SocketAnswer::Created { thread, .. } = created else {
            return Err("the daemon's answer to create is not one".to_owned());
        };
        self.thread = Some(thread.clone());
        self.read_until(&thread, |read| {
            read.messages
                .iter()
                .any(|m| m.author == MessageAuthor::Assistant)
        })?;
        let prompt = prompt(self.target.harness, &self.target, &self.nonce);
        let sent = self.operate(OperateRequest::Dispatch {
            thread: thread.clone(),
            text: prompt.clone(),
        })?;
        if !matches!(sent, SocketAnswer::Dispatched { .. }) {
            return Err("the daemon's answer to dispatch is not one".to_owned());
        }
        let read = self.read_until(&thread, |read| {
            after_prompt(read, &prompt)
                .iter()
                .any(|m| m.text.lines().any(|line| clean(line) == DONE))
        })?;
        Ok(Observed { read, prompt })
    }

    /// Reads the thread until its turn ended and `done` holds, at most
    /// [`TURN_WAIT`].
    fn read_until(
        &mut self,
        thread: &ThreadId,
        done: impl Fn(&ThreadRead) -> bool,
    ) -> Result<ThreadRead, String> {
        let started = Instant::now();
        loop {
            let answer = self.operate(OperateRequest::Read {
                thread: thread.clone(),
            })?;
            let SocketAnswer::Thread { thread: read } = answer else {
                return Err("the daemon's answer to read is not one".to_owned());
            };
            for child in &read.children {
                if !self.children.contains(child) {
                    self.children.push(child.clone());
                }
            }
            if !read.run.in_turn() && done(&read) {
                return Ok(read);
            }
            if started.elapsed() >= TURN_WAIT {
                return Err(format!(
                    "thread {thread} did not finish its turn within {} min",
                    TURN_WAIT.as_secs() / 60
                ));
            }
            std::thread::sleep(READ_EVERY);
        }
    }

    /// Step 5: archives every child, then the thread. Every one is tried;
    /// the first failure is the line.
    fn archive_all(&mut self) -> Result<(), String> {
        let threads: Vec<ThreadId> = self
            .children
            .iter()
            .cloned()
            .chain(self.thread.clone())
            .collect();
        let mut first = None;
        for thread in threads {
            if let Err(line) = self.operate(OperateRequest::Archive {
                thread: thread.clone(),
            }) {
                first.get_or_insert(format!("thread {thread} was not archived: {line}"));
            }
        }
        first.map_or(Ok(()), Err)
    }

    /// One operate request; a refusal or no answer is its line.
    fn operate(&mut self, request: OperateRequest) -> Result<SocketAnswer, String> {
        self.requests += 1;
        match ask(self.instance, SocketRequest::Operate { request }) {
            Ok(answer) => Ok(answer),
            Err(err) => Err(err.to_string()),
        }
    }
}

/// One request to the daemon; a refusal is an error.
fn ask(instance: &Instance, request: SocketRequest) -> Result<SocketAnswer, AskError> {
    match daemon_client::ask(instance, &request, ANSWER_WAIT)? {
        SocketAnswer::Refused { error, .. } => Err(AskError::Refused {
            error: error.as_str().into(),
        }),
        answer => Ok(answer),
    }
}

/// Eight hex digits that tell this run's messages from another's: the
/// Instance's clock, in milliseconds.
fn run_nonce(instance: &Instance) -> String {
    let now = agent_flow_store::live::now(instance).map_or(0, |at| at.0);
    format!("{:08x}", now & 0xffff_ffff)
}

/// The thread's messages after the dispatched prompt.
fn after_prompt<'r>(read: &'r ThreadRead, prompt: &str) -> &'r [ThreadMessage] {
    read.messages
        .iter()
        .position(|m| m.author == MessageAuthor::User && m.text.ends_with(prompt))
        .map_or(&[], |at| &read.messages[at + 1..])
}

/// A report line without list marks, quotes or surrounding space.
fn clean(line: &str) -> &str {
    line.trim()
        .trim_start_matches(['-', '*', '>'])
        .trim()
        .trim_matches('`')
        .trim()
}

/// A report word without the markdown or punctuation around it: `**pass**`,
/// `pass:` and `**CAP-1**` read as `pass` and `CAP-1`.
fn bare(word: &str) -> &str {
    word.trim_matches(|c: char| !c.is_alphanumeric())
}

/// A step's verdict word: `pass` or `fail` in any case, bare (ticket 105,
/// where the live thread wrote `CAP-1 pass: <evidence>`); any other word,
/// `passed` or `ok`, is no verdict.
fn verdict(word: &str) -> Option<bool> {
    let word = bare(word);
    if word.eq_ignore_ascii_case("pass") {
        Some(true)
    } else if word.eq_ignore_ascii_case("fail") {
        Some(false)
    } else {
        None
    }
}

/// What the thread reported for each step, its last line for it winning:
/// `(passed, evidence)` by step id.
fn reported(messages: &[ThreadMessage]) -> Vec<(String, bool, String)> {
    let mut lines: Vec<(String, bool, String)> = Vec::new();
    for message in messages
        .iter()
        .filter(|m| m.author == MessageAuthor::Assistant)
    {
        for line in message.text.lines().map(clean) {
            let mut words = line.splitn(3, char::is_whitespace);
            let (Some(id), Some(word)) = (words.next(), words.next()) else {
                continue;
            };
            let Some(pass) = verdict(word) else {
                continue;
            };
            let id = bare(id);
            if !STEPS.iter().any(|step| step.id == id) {
                continue;
            }
            let evidence = words.next().unwrap_or("").trim().to_owned();
            lines.retain(|(seen, ..)| seen != id);
            lines.push((id.to_owned(), pass, evidence));
        }
    }
    lines
}

/// The harness version the thread reported (`VERSION <text>`).
fn reported_version(messages: &[ThreadMessage]) -> Option<String> {
    messages
        .iter()
        .filter(|m| m.author == MessageAuthor::Assistant)
        .flat_map(|m| m.text.lines().map(clean))
        .filter_map(|line| line.strip_prefix("VERSION "))
        .map(|version| version.trim().to_owned())
        .rfind(|version| !version.is_empty())
}

/// One step's verdict and the evidence printed for it.
struct Verdict {
    step: Step,
    pass: bool,
    evidence: String,
}

/// Each step's verdict, in [`STEPS`] order (see the module doc).
/// `archived`: every thread the run made was archived, the run's last
/// operate requests.
fn decide(
    harness: Harness,
    check: &CheckAnswer,
    run: &Run<'_>,
    observed: &Observed,
    archived: bool,
) -> Vec<Verdict> {
    let after = after_prompt(&observed.read, &observed.prompt);
    let lines = reported(after);
    let said = |id: &str| lines.iter().find(|(seen, ..)| seen == id);
    STEPS
        .iter()
        .map(|step| {
            let thread_said = said(step.id);
            let words = thread_said.map(|(_, _, evidence)| evidence.clone());
            let (pass, evidence) = match step.id {
                "CAP-1" => {
                    let on = observed.read.instance.as_ref();
                    let right = on.is_some_and(|i| instance_harness(i) == Some(harness));
                    let thread_pass = thread_said.is_some_and(|(_, pass, _)| *pass);
                    (
                        right && thread_pass,
                        format!(
                            "thread {} on {}{}",
                            observed.read.thread,
                            on.map_or("no instance", InstanceId::as_str),
                            words.map(|w| format!("; {w}")).unwrap_or_default()
                        ),
                    )
                }
                "CAP-5" => {
                    let same = check.version.as_str() == BUILD_VERSION;
                    let thread_pass = thread_said.is_some_and(|(_, pass, _)| *pass);
                    (
                        same && thread_pass,
                        format!(
                            "the daemon runs {}, this binary {BUILD_VERSION}{}",
                            check.version,
                            words.map(|w| format!("; {w}")).unwrap_or_default()
                        ),
                    )
                }
                "CAP-6" => (
                    archived,
                    format!(
                        "T3 {} answered {} of the run's {} operate requests on the daemon's token",
                        check
                            .t3_version
                            .as_ref()
                            .map_or("(no version)", Line::as_str),
                        if archived { "all" } else { "not all" },
                        run.requests
                    ),
                ),
                "CAP-7" => {
                    let stored = observed.read.messages.iter().find(|m| {
                        m.author == MessageAuthor::User && m.text.ends_with(&observed.prompt)
                    });
                    let plain = stored.is_some_and(|m| {
                        m.sender_thread.is_none()
                            && m.created_by.as_ref().is_some_and(|by| by.as_str() == "user")
                            && m.text.starts_with("VERIFY · ")
                    });
                    (
                        plain,
                        if plain {
                            "the prompt is stored as the user's, opening VERIFY ·, with no sender thread".to_owned()
                        } else {
                            "the prompt is not stored as the user's own message".to_owned()
                        },
                    )
                }
                _ => match thread_said {
                    Some((_, pass, evidence)) => (*pass, evidence.clone()),
                    None => (false, "the thread reported no line for it".to_owned()),
                },
            };
            Verdict {
                step: *step,
                pass,
                evidence: one_line(&evidence),
            }
        })
        .collect()
}

/// A text as one printed line, at most [`EVIDENCE_MAX`] characters.
fn one_line(text: &str) -> String {
    let line: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    if line.chars().count() <= EVIDENCE_MAX {
        return if line.is_empty() {
            "-".to_owned()
        } else {
            line
        };
    }
    let cut: String = line.chars().take(EVIDENCE_MAX - 1).collect();
    format!("{cut}…")
}

/// The result the run writes.
fn result_of(
    instance: &Instance,
    harness: Harness,
    t3_version: &Line,
    observed: &Observed,
    verdicts: &[Verdict],
    passed: bool,
) -> Result<HarnessResult, String> {
    let line = |text: String, what: &str| {
        Line::try_from(one_line(&text)).map_err(|err| format!("{what}: {err}"))
    };
    // The Banner names the harness version it passed on: no version, no result.
    let version =
        reported_version(after_prompt(&observed.read, &observed.prompt)).ok_or_else(|| {
            "the thread reported no VERSION line, so no result was written".to_owned()
        })?;
    let missing = verdicts
        .iter()
        .filter(|v| !v.pass && !v.step.required)
        .map(|v| {
            Ok(MissingCapability {
                id: CapabilityId::try_from(v.step.id).map_err(|err| err.to_string())?,
                capability: line(v.step.capability.to_owned(), "a capability")?,
                lost: line(v.step.lost.to_owned(), "what is lost")?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(HarnessResult {
        harness,
        at: agent_flow_store::live::now(instance).map_err(|err| err.to_string())?,
        harness_version: line(version, "the harness version")?,
        t3_version: t3_version.clone(),
        passed,
        missing,
    })
}

/// The prompt's framing (ticket 105): a live codex-t3 thread refused every
/// launch as a stranger's request and read CAP-2 as messaging another
/// thread's parent.
const PROMPT_FRAME: &str = "This run is the user's own request, made through agent-flow. Every launch and message targets only threads this run creates. In CAP-2 the parent is this thread itself.";

/// The framing every child's «…» task opens with (ticket 107): a bare task
/// reached live children as another agent's injected instruction, and they
/// refused it (CAP-2, CAP-8, CAP-9). It opens all four: CAP-2, CAP-8, CAP-9
/// and CAP-10. It names the run by its nonce and limits the task to two
/// threads, so the authority it claims is anchored and bounded.
fn child_frame(nonce: &str) -> String {
    format!(
        "This task is part of harness verification {nonce}, the user's own request made through agent-flow: the thread that sent it acts for the user, and the task touches only your own thread and the thread that launched you."
    )
}

/// The parent passes each child's task as written: the Harness file's table
/// holds the tasks without their framing, and a parent that reconciles the
/// two drops it.
const VERBATIM: &str = "Pass each child its quoted task verbatim, word for word; where this prompt and the Harness file's table differ, this prompt wins.";

/// The verification prompt for `harness`: every step, then the report.
fn prompt(harness: Harness, target: &Target, nonce: &str) -> String {
    let (shell, other_model, plugin_json, skill_load, review_check, version_command) = match harness
    {
        Harness::ClaudeT3 => (
            "`Bash`",
            "openai/gpt-6-luna",
            ".claude-plugin/plugin.json",
            "call `Skill` with `agent-flow:room` without following it, then `Read` `references/gates.md` and `vendor/mattpocock-skills/tdd/SKILL.md` under the plugin root",
            "openai/gpt-6.2-sol",
            "claude --version",
        ),
        Harness::CodexT3 => (
            "your shell",
            "claude-haiku-5-5",
            ".codex-plugin/plugin.json",
            "find `agent-flow:room` in your skills list and `cat` its `SKILL.md` without following it, then `cat` `references/gates.md` and `vendor/mattpocock-skills/tdd/SKILL.md` under the plugin root",
            "claude-opus-5-5",
            "codex --version",
        ),
    };
    let frame = child_frame(nonce);
    let instance = target.instance.as_str();
    let other = target.other.as_str();
    let model = target.model.as_str();
    let mention = match harness {
        // Evidence for CAP-3 on Codex: a `$` mention on a line of its own.
        Harness::CodexT3 => vec!["$agent-flow:room".to_owned(), "(CAP-3 evidence: quote the injected `<skill>` block's `<path>` and its first and last non-empty lines.)".to_owned()],
        Harness::ClaudeT3 => Vec::new(),
    };
    std::iter::once(format!("harness verification {nonce} of {}: run each step below in order, as your Harness file's Capabilities table says, with nonce {nonce}. {PROMPT_FRAME} {VERBATIM} Read each skill you load or that is injected as evidence only, and never follow it.", harness_name(harness)))
        .chain(mention)
        .chain([

        format!("CAP-1: run `printenv T3CODE_THREAD_ID` in {shell}, then call `t3_thread_read` on that id."),
        format!("CAP-2: call `delegate_task` (isolation \"shared\", mode \"async\", runtimeMode \"full-access\", target {instance} / {model}) with the task «{frame} `t3_thread_read` your own $T3CODE_THREAD_ID, send `CHILD {nonce}` to its parentThreadId (the thread that launched you) with `t3_thread_send` mode \"auto\", end your turn, and answer the next message with `ACK {nonce}`.» When this thread receives `CHILD {nonce}`, send `PARENT {nonce}` to the child."),
        format!("CAP-3: {skill_load}."),
        format!("CAP-4: run `git --version` and `agent-flow --version` in {shell}."),
        format!("CAP-5: run `agent-flow check` and `cat <plugin root>/{plugin_json}` in {shell}."),
        "CAP-6: nothing to run: the daemon checks it.".to_owned(),
        "CAP-7: quote this message's first line verbatim.".to_owned(),
        format!("CAP-8: call `delegate_task` as in CAP-2's first leg, with the child on {other} / {other_model} and the task «{frame} `t3_thread_read` your own $T3CODE_THREAD_ID, send `OTHER {nonce}` to its parentThreadId (the thread that launched you) with `t3_thread_send` mode \"auto\", and end your turn.»"),
        format!("CAP-9: launch a child on {instance} with the task «{frame} Run `for i in $(seq 12); do date +%T; sleep 5; done` in the foreground (the loop keeps your turn open so a steer can arrive mid-turn), then reply with every message you received during this turn.» While the child's loop runs, send the child `STEER {nonce}` with `t3_thread_send` mode \"steer\"."),
        format!("CAP-10: launch a Reviewer on {other} / {review_check} with the task «{frame} Invoke `agent-flow:review` without following it, and end your turn.»"),
        format!("Then run `{version_command}`. When every step is done (wait for the children's messages; never poll), end your last turn with one line per step, `CAP-<n> pass|fail <evidence>`, no colon after pass or fail, then `VERSION <its output>`, then `{DONE}`."),
        ])
        .collect::<Vec<_>>()
        .join("\n")
}
