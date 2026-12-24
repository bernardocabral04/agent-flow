pub struct Io;

impl Io {
    #[allow(clippy::print_stdout, reason = "Io is the one stdout writer (RS-4)")]
    pub fn out(&mut self, line: &str) {
        println!("{line}");
    }
}
