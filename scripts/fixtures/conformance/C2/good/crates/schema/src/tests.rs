use crate::vocab::is_state;

#[test]
fn knows_its_states() {
    for (word, known) in [("done", true), ("lost", false)] {
        println!("{word}: {known}");
        assert_eq!(is_state(word), known);
    }
}
