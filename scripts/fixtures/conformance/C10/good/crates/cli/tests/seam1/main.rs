// A Seam 1 case may pipe the binary through a shell (the carried head -1 bug).
use std::process::Command;

#[test]
fn drill_piped_to_head() {
    let _ = Command::new("/bin/sh").args(["-c", "agent-flow drill | head -1"]).status();
}
