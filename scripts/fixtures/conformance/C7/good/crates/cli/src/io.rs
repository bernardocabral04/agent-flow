pub struct Io;

impl Io {
    /// Ends the verb with its code; the one exit outside `main` (RS-4).
    #[allow(clippy::exit, reason = "Io owns the process's exit (RS-4)")]
    pub fn exit_with(&mut self, code: i32) -> ! {
        std::process::exit(code)
    }
}
