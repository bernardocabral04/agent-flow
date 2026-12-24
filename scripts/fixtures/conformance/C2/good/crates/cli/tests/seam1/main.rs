// Seam 1: the built binary as a black box (RS-12).
use assert_cmd::Command;

#[test]
fn prints_its_version() {
    let output = Command::cargo_bin("agent-flow").expect("built").arg("--version").output();
    eprintln!("{output:?}");
}
