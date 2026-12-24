//! `ExecError`: why an outside program gave no answer, as one line headed by
//! the program (EXE-2, RS-5). No variant holds the program's stdout, so a
//! token a program prints never reaches a log, a refusal or a Record.

use std::time::Duration;

/// One failed run of an outside program. Each variant displays as one line,
/// `<program>: <what happened>`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ExecError {
    /// No program of that name on the PATH the process started with.
    #[error("{program}: not found on PATH")]
    NotFound { program: String },

    /// The program did not exit within its `Call`'s timeout, and was killed.
    #[error("{program}: no answer within {}", seconds(*.timeout))]
    Timeout { program: String, timeout: Duration },

    /// The program exited non-zero. `line` is stderr's first line that is not
    /// blank, at most 200 characters, or `None` when stderr was blank.
    #[error("{program}: exited {code}{}", colon(.line.as_deref()))]
    Exited {
        program: String,
        code: i32,
        line: Option<String>,
    },

    /// The program was ended by a signal it did not get from exec.
    #[error("{program}: killed by {signal}")]
    Killed { program: String, signal: String },

    /// stdout cannot be the answer: above 1 MB, however the program ended
    /// (it is killed then), or not UTF-8 after an exit 0. `what` names which,
    /// never the bytes.
    #[error("{program}: unreadable output ({what})")]
    Unreadable { program: String, what: String },

    /// The program could not be started for a reason other than its absence:
    /// not a bare name, not executable, a missing working directory.
    #[error("{program}: could not start ({reason})")]
    CouldNotStart { program: String, reason: String },
}

/// `30 s`, `0.5 s`: a timeout as EXE-2's line writes it.
fn seconds(timeout: Duration) -> String {
    if timeout.subsec_nanos() == 0 {
        return format!("{} s", timeout.as_secs());
    }
    let text = format!("{:.3}", timeout.as_secs_f64());
    format!("{} s", text.trim_end_matches('0').trim_end_matches('.'))
}

fn colon(line: Option<&str>) -> String {
    line.map(|line| format!(": {line}")).unwrap_or_default()
}
