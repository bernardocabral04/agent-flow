pub fn hours(minutes: u64) -> u64 {
    minutes / 60
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a table test fails on its first bad row")]
pub(crate) mod tests {
    #[test]
    fn rounds_down() {
        assert_eq!(super::hours(119), 1);
    }
}
