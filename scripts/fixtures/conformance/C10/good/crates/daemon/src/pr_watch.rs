use agent_flow_exec::Call;

/// Asks `gh` for the PR's state; each argument is one element (EXE-1).
pub fn pr_view(number: u32) -> Call {
    Call {
        program: "gh".to_owned(),
        args: vec!["pr".into(), "view".into(), number.to_string(), "--json".into(), "state".into()],
    }
}

/// `ssh`, `ssh -c <cipher>`, `git -c` and a word ending in sh are not a shell.
pub fn mac(host: &str) -> Call {
    let flags = ["-c", "commit.gpgsign=false"];
    let _ = (flags, "ssh -c aes128-ctr", "push", "bash-completion", "finish");
    Call { program: "ssh".to_owned(), args: vec![host.to_owned(), "agent-flow".into()] }
}
