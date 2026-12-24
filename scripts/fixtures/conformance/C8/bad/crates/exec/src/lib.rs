pub fn argv(program: &str) -> Vec<String> {
    vec![program.to_owned()]
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #[test]
    fn keeps_the_program() {
        assert_eq!(super::argv("git"), ["git"]);
    }
}
