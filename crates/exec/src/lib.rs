//! exec: the one way agent-flow runs an outside program (EXE-1, EXE-2;
//! ADR 0040). A verb calls [`run_blocking`]; `daemon` and `t3` await [`run`].
//!
//! - The program is a bare name, found on the PATH the process started with.
//!   Each argument is one element of `args`: there is no shell and no `sh -c`.
//! - stdin is null unless the [`Call`] carries bytes, so no program can prompt.
//! - The child runs in its own process group. The group is killed when a
//!   call fails: at its timeout, at the 1 MB overflow, or when the call is
//!   dropped. A caller killed by a signal is out of scope (the daemon's
//!   graceful shutdown drops its in-flight calls, ticket 41). After a clean
//!   exit the group is left alone, since its pid may be reused.
//! - The answer is stdout, as UTF-8, at most 1 MB. A failure is one
//!   [`ExecError`] line that never quotes stdout. Both runners decide it in
//!   one place, so they always agree.
//!
//! This crate depends on no crate of the workspace (RS-16), and only it starts
//! a process (C7).
//!
//! On Linux, [`replace_self`] replaces this process's own image with its own
//! binary and one more variable: no outside program and no child (ticket 94).

mod error;

pub use error::ExecError;

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::PathBuf;
use std::process::{ExitStatus, Stdio};
use std::time::{Duration, Instant};

use nix::errno::Errno;
use nix::poll::{PollFd, PollFlags, PollTimeout, poll};
use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};

/// Above this many bytes, stdout is unreadable output (EXE-2).
pub const STDOUT_LIMIT: usize = 1024 * 1024;

/// The most characters of stderr's first line an [`ExecError::Exited`] keeps.
pub const STDERR_LINE_LIMIT: usize = 200;

/// How much of stderr is kept to find its first line; the rest is read and dropped.
const STDERR_KEPT: usize = 64 * 1024;

/// The longest pause between two looks at a blocking child whose pipes closed.
const POLL_CAP: Duration = Duration::from_millis(20);

/// One run of an outside program.
///
/// `env` adds variables to the child's environment (an adapter's
/// non-interactive switch, `GH_PROMPT_DISABLED=1`, EXE-3); it never sets
/// `PATH`, which stays the caller's. `cwd` is the child's working directory,
/// the caller's when `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub program: String,
    pub args: Vec<String>,
    pub timeout: Duration,
    pub stdin: Option<Vec<u8>>,
    pub env: Vec<(String, String)>,
    pub cwd: Option<PathBuf>,
}

impl Call {
    /// A call with null stdin, no added environment and the caller's directory.
    pub fn new<A, S>(program: impl Into<String>, args: A, timeout: Duration) -> Call
    where
        A: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Call {
            program: program.into(),
            args: args.into_iter().map(Into::into).collect(),
            timeout,
            stdin: None,
            env: Vec::new(),
            cwd: None,
        }
    }

    /// Feeds these bytes to the program's stdin, then closes it.
    pub fn stdin(mut self, bytes: impl Into<Vec<u8>>) -> Call {
        self.stdin = Some(bytes.into());
        self
    }

    /// Adds one variable to the program's environment.
    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Call {
        self.env.push((key.into(), value.into()));
        self
    }

    /// Runs the program in this directory.
    pub fn cwd(mut self, dir: impl Into<PathBuf>) -> Call {
        self.cwd = Some(dir.into());
        self
    }
}

/// Runs the call to its end and returns its stdout, blocking the caller. A
/// verb's way (RS-7): no thread and no runtime. One `poll(2)` loop reads both
/// pipes, so a chatty program never blocks on a full pipe, and neither stream
/// is kept past its cap.
pub fn run_blocking(call: &Call) -> Result<String, ExecError> {
    let program = check(call)?;
    let stdin = match &call.stdin {
        None => Stdio::null(),
        Some(bytes) => Stdio::from(stdin_file(bytes).map_err(|err| ExecError::CouldNotStart {
            program: program.clone(),
            reason: format!("no temp file: {err}"),
        })?),
    };
    let mut command = command(call);
    command
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = command.spawn().map_err(|e| spawn_error(&program, &e))?;
    let ending = Blocking::new(child).finish(call.timeout);
    classify(program, call.timeout, ending)
}

/// Runs the call to its end and returns its stdout, on the daemon's runtime.
/// The child's process group is killed at its timeout, at an overflow, and
/// when this future is dropped.
pub async fn run(call: &Call) -> Result<String, ExecError> {
    let program = check(call)?;
    let mut command = tokio::process::Command::from(command(call));
    command
        .stdin(if call.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = command.spawn().map_err(|e| spawn_error(&program, &e))?;
    // Declared after `child`, so it is dropped first: the whole group goes.
    let mut group = Group::of(child.id());
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let finished = async {
        let feed = async {
            if let (Some(mut pipe), Some(bytes)) = (stdin, call.stdin.as_deref()) {
                // A program that exits without reading its stdin is not a failure.
                let _ = pipe.write_all(bytes).await;
            }
            Ok(())
        };
        let streams = tokio::try_join!(
            feed,
            capture(stdout, Capture::stdout()),
            capture(stderr, Capture::stderr())
        );
        let ((), stdout, stderr) = match streams {
            Ok(streams) => streams,
            Err(Overflow) => return Ending::Overflow,
        };
        match child.wait().await {
            Ok(status) => Ending::Exited {
                status,
                stdout,
                stderr,
            },
            Err(err) => Ending::Lost(err),
        }
    };
    let ending = tokio::time::timeout(call.timeout, finished)
        .await
        .unwrap_or(Ending::Timeout);
    if matches!(ending, Ending::Exited { .. }) {
        group.disarm();
    }
    classify(program, call.timeout, ending)
}

/// Replaces this process's image with its own binary (`/proc/self/exe`), the
/// same argv and its environment plus `add_env`, through `execve(2)`. It is
/// not an outside program: the pid, the parent and the inherited stdio stay.
/// It never returns on success; it returns why it failed.
#[cfg(target_os = "linux")]
pub fn replace_self(add_env: &[(&str, &str)]) -> Result<std::convert::Infallible, ExecError> {
    let (argv, envp) = self_arrays(std::env::args_os(), std::env::vars_os(), add_env)?;
    nix::unistd::execve(c"/proc/self/exe", &argv, &envp).map_err(|errno| ExecError::CouldNotStart {
        program: SELF.into(),
        reason: errno.desc().into(),
    })
}

/// [`replace_self`]'s program, as its error line names it.
#[cfg(target_os = "linux")]
const SELF: &str = "/proc/self/exe";

/// The argv and environment [`replace_self`] hands `execve`: `args` as they
/// are, then `env` with each added variable set, in place of one of the same
/// name. Refused: a NUL byte anywhere.
#[cfg(target_os = "linux")]
fn self_arrays(
    args: impl IntoIterator<Item = std::ffi::OsString>,
    env: impl IntoIterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
    add_env: &[(&str, &str)],
) -> Result<(Vec<std::ffi::CString>, Vec<std::ffi::CString>), ExecError> {
    use std::ffi::{CString, OsString};
    use std::os::unix::ffi::OsStringExt;

    let c_string = |bytes: OsString| {
        CString::new(bytes.into_vec()).map_err(|_| ExecError::CouldNotStart {
            program: SELF.into(),
            reason: "a NUL byte in an argument or variable".into(),
        })
    };
    let argv = args
        .into_iter()
        .map(c_string)
        .collect::<Result<Vec<_>, _>>()?;
    let kept = env
        .into_iter()
        .filter(|(key, _)| !add_env.iter().any(|(added, _)| key == added))
        .map(|(mut key, value)| {
            key.push("=");
            key.push(value);
            key
        });
    let added = add_env
        .iter()
        .map(|(key, value)| OsString::from(format!("{key}={value}")));
    let envp = kept
        .chain(added)
        .map(c_string)
        .collect::<Result<Vec<_>, _>>()?;
    Ok((argv, envp))
}

/// The program's name for its error lines, once it is known to be a bare
/// name and its working directory exists.
fn check(call: &Call) -> Result<String, ExecError> {
    let bare = !call.program.is_empty()
        && !call.program.contains('/')
        && !call
            .program
            .chars()
            .any(|c| c.is_whitespace() || c.is_control());
    if !bare {
        return Err(ExecError::CouldNotStart {
            program: format!("{:?}", call.program),
            reason: "not a bare program name".into(),
        });
    }
    if let Some(key) = call
        .env
        .iter()
        .map(|(key, _)| key)
        .find(|key| *key == "PATH")
    {
        return Err(ExecError::CouldNotStart {
            program: call.program.clone(),
            reason: format!("{key} is the caller's, not the call's"),
        });
    }
    if let Some(dir) = &call.cwd
        && !dir.is_dir()
    {
        return Err(ExecError::CouldNotStart {
            program: call.program.clone(),
            reason: format!("no directory {}", dir.display()),
        });
    }
    Ok(call.program.clone())
}

/// The program, its argv, the added environment, the working directory and
/// its own process group: what both runners start, before they choose the
/// child's streams.
fn command(call: &Call) -> std::process::Command {
    let mut command = std::process::Command::new(&call.program);
    // Its own process group, so a timeout kills what the program started too.
    command.process_group(0);
    command.args(&call.args);
    for (key, value) in &call.env {
        command.env(key, value);
    }
    if let Some(dir) = &call.cwd {
        command.current_dir(dir);
    }
    command
}

fn spawn_error(program: &str, err: &std::io::Error) -> ExecError {
    match err.kind() {
        std::io::ErrorKind::NotFound => ExecError::NotFound {
            program: program.to_owned(),
        },
        std::io::ErrorKind::PermissionDenied => ExecError::CouldNotStart {
            program: program.to_owned(),
            reason: "permission denied".into(),
        },
        _ => ExecError::CouldNotStart {
            program: program.to_owned(),
            reason: err.to_string(),
        },
    }
}

fn stdin_file(bytes: &[u8]) -> std::io::Result<File> {
    let mut file = tempfile::tempfile()?;
    file.write_all(bytes)?;
    file.seek(SeekFrom::Start(0))?;
    Ok(file)
}

/// How a run ended, before it is one answer or one [`ExecError`].
enum Ending {
    /// The program exited, both pipes closed, and stdout stayed under its cap.
    Exited {
        status: ExitStatus,
        stdout: Vec<u8>,
        stderr: Vec<u8>,
    },
    /// stdout passed [`STDOUT_LIMIT`]; the group was killed then.
    Overflow,
    /// The timeout passed first; the group was killed then.
    Timeout,
    /// Waiting on the child failed.
    Lost(std::io::Error),
}

/// The one answer of both runners (EXE-2). stdout above 1 MB is unreadable
/// output however the program ended, so the answer never depends on whether
/// the cap or the exit was seen first.
fn classify(program: String, timeout: Duration, ending: Ending) -> Result<String, ExecError> {
    let (status, stdout, stderr) = match ending {
        Ending::Exited {
            status,
            stdout,
            stderr,
        } => (status, stdout, stderr),
        Ending::Overflow => {
            return Err(ExecError::Unreadable {
                program,
                what: "more than 1 MB".into(),
            });
        }
        Ending::Timeout => return Err(ExecError::Timeout { program, timeout }),
        Ending::Lost(err) => {
            return Err(ExecError::CouldNotStart {
                program,
                reason: format!("lost the child: {err}"),
            });
        }
    };
    match status.code() {
        Some(0) => String::from_utf8(stdout).map_err(|_| ExecError::Unreadable {
            program,
            what: "not UTF-8".into(),
        }),
        Some(code) => Err(ExecError::Exited {
            program,
            code,
            line: first_line(&stderr),
        }),
        None => Err(ExecError::Killed {
            program,
            signal: signal_name(status.signal()),
        }),
    }
}

/// stdout passed its cap.
struct Overflow;

/// What a runner keeps of one stream: stdout up to its cap, past which the run
/// is an [`Overflow`]; stderr's first [`STDERR_KEPT`] bytes, the rest drained.
struct Capture {
    kept: Vec<u8>,
    cap: usize,
    refuse_past_cap: bool,
}

impl Capture {
    fn stdout() -> Capture {
        Capture {
            kept: Vec::new(),
            cap: STDOUT_LIMIT,
            refuse_past_cap: true,
        }
    }

    fn stderr() -> Capture {
        Capture {
            kept: Vec::new(),
            cap: STDERR_KEPT,
            refuse_past_cap: false,
        }
    }

    fn take(&mut self, chunk: &[u8]) -> Result<(), Overflow> {
        let room = self.cap.saturating_sub(self.kept.len());
        if self.refuse_past_cap && chunk.len() > room {
            return Err(Overflow);
        }
        self.kept.extend_from_slice(&chunk[..chunk.len().min(room)]);
        Ok(())
    }
}

/// Reads a pipe to its end into its [`Capture`]; stops at an overflow.
async fn capture(
    pipe: Option<impl AsyncRead + Unpin>,
    mut capture: Capture,
) -> Result<Vec<u8>, Overflow> {
    let Some(mut pipe) = pipe else {
        return Ok(capture.kept);
    };
    let mut buffer = [0u8; 8192];
    loop {
        match pipe.read(&mut buffer).await {
            Ok(0) | Err(_) => return Ok(capture.kept),
            Ok(n) => capture.take(&buffer[..n])?,
        }
    }
}

/// Kills a child's process group when dropped, unless the run ended.
struct Group(Option<Pid>);

impl Group {
    fn of(pid: Option<u32>) -> Group {
        Group(
            pid.and_then(|pid| i32::try_from(pid).ok())
                .map(Pid::from_raw),
        )
    }

    fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        if let Some(group) = self.0 {
            // The group may be gone already; nothing is left to kill then.
            let _ = killpg(group, Signal::SIGKILL);
        }
    }
}

/// A blocking child: its pipes, read by one `poll(2)` loop, and its group,
/// killed and the child reaped when dropped before it exited.
struct Blocking {
    child: std::process::Child,
    group: Group,
}

impl Blocking {
    fn new(child: std::process::Child) -> Blocking {
        let group = Group::of(Some(child.id()));
        Blocking { child, group }
    }

    fn finish(mut self, timeout: Duration) -> Ending {
        let deadline = Instant::now() + timeout;
        let mut pipes = [
            (self.child.stdout.take().map(pipe_file), Capture::stdout()),
            (self.child.stderr.take().map(pipe_file), Capture::stderr()),
        ];
        let mut buffer = [0u8; 8192];
        while pipes.iter().any(|(pipe, _)| pipe.is_some()) {
            let Some(left) = left(deadline) else {
                return Ending::Timeout;
            };
            let ready = match ready(&pipes, left) {
                Ok(ready) => ready,
                Err(Errno::EINTR) => continue,
                Err(err) => return Ending::Lost(err.into()),
            };
            for index in ready {
                let (pipe, capture) = &mut pipes[index];
                let Some(file) = pipe else { continue };
                match file.read(&mut buffer) {
                    Ok(0) => *pipe = None,
                    Ok(n) => {
                        if capture.take(&buffer[..n]).is_err() {
                            return Ending::Overflow;
                        }
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => *pipe = None,
                }
            }
        }
        // Both pipes are closed; the program may still run without them.
        let mut pause = Duration::from_millis(1);
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    self.group.disarm();
                    let [(_, stdout), (_, stderr)] = pipes;
                    return Ending::Exited {
                        status,
                        stdout: stdout.kept,
                        stderr: stderr.kept,
                    };
                }
                Ok(None) => {}
                Err(err) => return Ending::Lost(err),
            }
            let Some(left) = left(deadline) else {
                return Ending::Timeout;
            };
            std::thread::sleep(pause.min(left));
            pause = (pause * 2).min(POLL_CAP);
        }
    }
}

impl Drop for Blocking {
    fn drop(&mut self) {
        if let Some(group) = self.group.0.take() {
            let _ = killpg(group, Signal::SIGKILL);
            // Reaped, so it leaves no zombie.
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// The time left before the deadline, `None` once it has passed.
fn left(deadline: Instant) -> Option<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|left| !left.is_zero())
}

/// The indexes of the open pipes `poll(2)` finds readable or closed within `left`.
fn ready(pipes: &[(Option<File>, Capture); 2], left: Duration) -> nix::Result<Vec<usize>> {
    let (indexes, mut fds): (Vec<usize>, Vec<PollFd<'_>>) = pipes
        .iter()
        .enumerate()
        .filter_map(|(index, (pipe, _))| {
            pipe.as_ref()
                .map(|file| (index, PollFd::new(file.as_fd(), PollFlags::POLLIN)))
        })
        .unzip();
    let wait = PollTimeout::try_from(left).unwrap_or(PollTimeout::MAX);
    poll(&mut fds, wait)?;
    Ok(indexes
        .into_iter()
        .zip(&fds)
        .filter(|(_, fd)| fd.any().unwrap_or(true))
        .map(|(index, _)| index)
        .collect())
}

/// A child's pipe as a plain file, so both pipes are one type.
fn pipe_file(pipe: impl Into<OwnedFd>) -> File {
    File::from(pipe.into())
}

/// stderr's first line that is not blank, its control characters blanked,
/// at most [`STDERR_LINE_LIMIT`] characters.
fn first_line(stderr: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(stderr);
    let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    Some(
        line.chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .take(STDERR_LINE_LIMIT)
            .collect(),
    )
}

fn signal_name(signal: Option<i32>) -> String {
    match signal {
        Some(1) => "SIGHUP".into(),
        Some(2) => "SIGINT".into(),
        Some(6) => "SIGABRT".into(),
        Some(9) => "SIGKILL".into(),
        Some(11) => "SIGSEGV".into(),
        Some(13) => "SIGPIPE".into(),
        Some(15) => "SIGTERM".into(),
        Some(n) => format!("signal {n}"),
        None => "an unknown signal".into(),
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a test fails on its first bad step"
    )]

    use std::ffi::{CString, OsString};

    use super::{ExecError, self_arrays};

    /// Variables, `(name, value)`.
    type Vars<'a> = &'a [(&'a str, &'a str)];

    /// One row: the process's argv and environment, the added variables, and
    /// the argv and environment `execve` gets.
    struct Row<'a> {
        args: &'a [&'a str],
        env: Vars<'a>,
        added: Vars<'a>,
        argv: &'a [&'a str],
        envp: &'a [&'a str],
    }

    fn os(text: &str) -> OsString {
        OsString::from(text)
    }

    fn built<'a>(
        args: &'a [&'a str],
        env: Vars<'a>,
        added: Vars<'a>,
    ) -> Result<(Vec<CString>, Vec<CString>), ExecError> {
        self_arrays(
            args.iter().copied().map(os),
            env.iter().map(|(key, value)| (os(key), os(value))),
            added,
        )
    }

    fn texts(strings: &[CString]) -> Vec<&str> {
        strings.iter().map(|s| s.to_str().unwrap()).collect()
    }

    #[test]
    fn replace_self_keeps_argv_and_sets_each_added_variable_once() {
        let rows = [
            Row {
                args: &["agent-flow", "daemon"],
                env: &[("HOME", "/h"), ("PATH", "/bin")],
                added: &[("MALLOC_ARENA_MAX", "1")],
                argv: &["agent-flow", "daemon"],
                envp: &["HOME=/h", "PATH=/bin", "MALLOC_ARENA_MAX=1"],
            },
            Row {
                args: &["agent-flow", "daemon"],
                env: &[("MALLOC_ARENA_MAX", "8"), ("HOME", "/h")],
                added: &[("MALLOC_ARENA_MAX", "1")],
                argv: &["agent-flow", "daemon"],
                envp: &["HOME=/h", "MALLOC_ARENA_MAX=1"],
            },
            Row {
                args: &["/usr/bin/agent-flow", "a b", ""],
                env: &[("EMPTY", "")],
                added: &[],
                argv: &["/usr/bin/agent-flow", "a b", ""],
                envp: &["EMPTY="],
            },
            Row {
                args: &[],
                env: &[],
                added: &[("A", "x=y")],
                argv: &[],
                envp: &["A=x=y"],
            },
        ];
        for row in rows {
            let (argv, envp) = built(row.args, row.env, row.added).unwrap();
            assert_eq!(texts(&argv), row.argv, "{:?}", row.args);
            assert_eq!(texts(&envp), row.envp, "{:?} + {:?}", row.env, row.added);
        }
    }

    #[test]
    fn replace_self_refuses_a_nul_byte() {
        let refused: [(&[&str], Vars<'_>); 2] =
            [(&["agent\0flow"], &[]), (&["agent-flow"], &[("A", "x\0y")])];
        for (args, added) in refused {
            assert!(
                built(args, &[("HOME", "/h")], added).is_err(),
                "{args:?} {added:?}"
            );
        }
    }
}
