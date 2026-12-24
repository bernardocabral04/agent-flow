use std::process::Command as Spawn;

pub fn check() {
    let _ = std::process::Command::new("gh").status();
}

pub async fn later() {
    let _ = tokio::process::Command::new("gh").status().await;
}

pub fn bare() {
    let _ = Command::new("git");
}

use std::process::{Command as C, Stdio};
use tokio::io::AsyncReadExt;
use std::process::{
    ExitStatus,
    Command as Run,
};
