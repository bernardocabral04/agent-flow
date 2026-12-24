pub fn parse(word: &str) -> Option<u8> {
    word.parse().ok()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #[test]
    fn parses_a_number() {
        assert_eq!(super::parse("7"), Some(7));
    }
}
