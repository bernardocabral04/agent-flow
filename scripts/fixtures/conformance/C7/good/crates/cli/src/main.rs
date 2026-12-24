mod io;
mod refusal;

use std::process::{
    ExitCode,
};

fn main() -> ExitCode {
    refusal::install_panic_hook();
    std::process::ExitCode::SUCCESS
}
