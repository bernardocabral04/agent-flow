//! The blocking Unix-socket client: a verb's only reach into the daemon
//! (RS-7; spec "Crate: cli"). One JSON line per [`SocketRequest`], answered
//! by one JSON line, a [`SocketAnswer`] (`schema::socket`). It starts no
//! thread and no runtime: the whole exchange runs within one wait, and a
//! daemon that is down, silent or slower than the wait is "no answer".
//!
//! A verb that reads the live model passes the Board answer wait (one
//! second); only the drill passes its instance's wait, and `pair revoke` the
//! one a test instance sets (`AGENT_FLOW_TEST_ANSWER_WAIT`, VRB-6).

use std::fmt;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use agent_flow_schema::error::Reason;
use agent_flow_schema::socket::{SocketAnswer, SocketRequest, T3Facts};
use agent_flow_schema::vocab::EffortId;
use agent_flow_store::instance::Instance;

/// The most bytes one answer line may hold.
const MAX_ANSWER_BYTES: u64 = 16 * 1024 * 1024;

/// Why the daemon gave no usable answer, as one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskError {
    /// No daemon listens, or it did not answer within the wait.
    NoAnswer {
        /// The wait the verb had.
        wait: Duration,
        /// Whether a daemon took the connection. When none did, the request
        /// did nothing; when one did, it may have done what it was asked.
        reached: bool,
    },
    /// The daemon answered with a line that is not an answer to the request.
    Unreadable {
        /// Why, in one line.
        reason: Reason,
    },
    /// The daemon refused the request.
    Refused {
        /// Its one line.
        error: Reason,
    },
}

impl fmt::Display for AskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAnswer { wait, .. } => {
                write!(f, "no answer from the daemon within {}", wait_text(*wait))
            }
            Self::Unreadable { reason } => write!(f, "the daemon's answer is unreadable: {reason}"),
            Self::Refused { error } => write!(f, "the daemon refused: {error}"),
        }
    }
}

/// A wait as the lines name it: `1 s`, `300 ms`.
pub fn wait_text(wait: Duration) -> String {
    let millis = wait.as_millis();
    if millis.is_multiple_of(1000) {
        format!("{} s", millis / 1000)
    } else {
        format!("{millis} ms")
    }
}

/// Sends one request to the daemon on the Instance's local socket and reads
/// its one answer, all within `wait`. A `refused` answer is an answer: the
/// caller matches it.
pub fn ask(
    instance: &Instance,
    request: &SocketRequest,
    wait: Duration,
) -> Result<SocketAnswer, AskError> {
    let deadline = Instant::now() + wait;
    let no_answer = AskError::NoAnswer {
        wait,
        reached: true,
    };
    let left = || {
        deadline
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
    };
    let stream = UnixStream::connect(instance.local_socket()).map_err(|_| AskError::NoAnswer {
        wait,
        reached: false,
    })?;
    let line = serde_json::to_string(request).map_err(|err| AskError::Unreadable {
        reason: Reason::from_serde(&err),
    })?;
    let mut writer = &stream;
    writer
        .set_write_timeout(left())
        .and_then(|()| writer.write_all(format!("{line}\n").as_bytes()))
        .map_err(|_| no_answer.clone())?;
    let mut reader = BufReader::new((&stream).take(MAX_ANSWER_BYTES));
    let mut answer = Vec::new();
    // A read returns what has arrived; each read gets what is left of the wait.
    loop {
        let Some(left) = left() else {
            return Err(no_answer);
        };
        stream
            .set_read_timeout(Some(left))
            .map_err(|_| no_answer.clone())?;
        match reader.read_until(b'\n', &mut answer) {
            Ok(0) => break,
            Ok(_) if answer.ends_with(b"\n") => break,
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err(no_answer),
        }
    }
    if answer.is_empty() {
        return Err(no_answer);
    }
    serde_json::from_slice(&answer).map_err(|err| AskError::Unreadable {
        reason: Reason::from_serde(&err),
    })
}

/// The T3 facts the daemon holds, for one effort's threads or all, within
/// `wait`. With no answer the caller compiles with no facts (VRB-6).
pub fn ask_facts(
    instance: &Instance,
    effort: Option<&EffortId>,
    wait: Duration,
) -> Result<T3Facts, AskError> {
    let request = SocketRequest::Facts {
        effort: effort.cloned(),
    };
    match ask(instance, &request, wait)? {
        SocketAnswer::Facts { facts } => Ok(facts),
        SocketAnswer::Refused { error, .. } => Err(AskError::Refused {
            error: Reason::from(error.as_str()),
        }),
        _ => Err(AskError::Unreadable {
            reason: Reason::from("not an answer to facts"),
        }),
    }
}
