use agent_flow_exec::Call;

pub fn pr_view(number: u32) -> Call {
    Call { program: "sh".to_owned(), args: vec!["-c".into(), format!("gh pr view {number}")] }
}

pub fn bash() -> Call {
    Call {
        program: "/bin/bash".to_owned(),
        args: vec![],
    }
}
