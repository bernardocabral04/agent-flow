// Seam 1 runs the daemon as a child process (RS-12).
use std::process::Command;

#[test]
fn the_daemon_starts() {
    let mut daemon = Command::new(env!("CARGO_BIN_EXE_agent-flow"))
        .arg("daemon")
        .spawn()
        .expect("the daemon starts");
    daemon.kill().expect("the daemon stops");
}
