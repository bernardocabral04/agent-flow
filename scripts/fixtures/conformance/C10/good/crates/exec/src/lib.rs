//! Runs a program with an argv: there is no shell and no `sh -c` (EXE-1).

pub struct Call {
    pub program: String,
    pub args: Vec<String>,
}
