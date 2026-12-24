pub fn is_state(word: &str) -> bool {
    matches!(word, "ready" | "working" | "done")
}
