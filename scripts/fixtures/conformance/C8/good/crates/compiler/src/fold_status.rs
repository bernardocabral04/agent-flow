/// Folds one Status Record (a pure function: RS-13's unit tests cover it).
pub fn fold(lines: &[&str]) -> usize {
    lines.len()
}

#[cfg(test)]
mod tests {
    use super::fold;

    #[test]
    fn folds_each_row_of_the_table() {
        let rows: [(&[&str], usize); 2] = [(&[], 0), (&["a", "b"], 2)];
        for (lines, want) in rows {
            assert_eq!(fold(lines), want);
        }
    }

    #[test]
    fn the_source_holds_one_test_module() {
        let source = include_str!("fold_status.rs");
        assert_eq!(source.split("#[cfg(test)]").count(), 3);
    }
}
