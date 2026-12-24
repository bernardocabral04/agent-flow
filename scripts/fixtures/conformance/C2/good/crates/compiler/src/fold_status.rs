/// The number of tickets still open: a pure function, so it has a table test.
pub fn open_count(states: &[&str]) -> usize {
    states.iter().filter(|state| **state != "done").count()
}

#[cfg(test)]
mod tests {
    use super::open_count;

    #[test]
    fn counts_what_is_not_done() {
        for (states, open) in [(vec![], 0), (vec!["done", "working"], 1)] {
            dbg!(&states);
            println!("{states:?} -> {open}");
            assert_eq!(open_count(&states), open);
        }
    }
}
