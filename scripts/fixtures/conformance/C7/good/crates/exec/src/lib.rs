use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub struct Call {
    pub program: String,
    pub args: Vec<String>,
    pub timeout: Duration,
    pub stdin: Option<Vec<u8>>,
}

#[derive(Debug, thiserror::Error)]
pub enum ExecError {
    #[error("{0}: not found on PATH")]
    NotFound(String),
    #[error("{0}: no answer within {1} s")]
    Timeout(String, u64),
}

/// Runs a program with an argv and no shell, killed at its timeout (EXE-1).
pub fn run_blocking(call: &Call) -> Result<i32, ExecError> {
    let mut child = Command::new(&call.program)
        .args(&call.args)
        .stdin(Stdio::null())
        .spawn()
        .map_err(|_| ExecError::NotFound(call.program.clone()))?;
    let started = Instant::now();
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Ok(status.code().unwrap_or(1));
        }
        if started.elapsed() > call.timeout {
            let _ = child.kill();
            return Err(ExecError::Timeout(call.program.clone(), call.timeout.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
