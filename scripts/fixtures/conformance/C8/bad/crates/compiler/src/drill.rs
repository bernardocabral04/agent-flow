pub fn rule(n: u8) -> bool {
    n > 1
}

#[cfg(test)]
mod tests {
    #[test]
    fn each_row() {
        assert!(super::rule(2));
    }
}

#[cfg(test)]
mod scenarios {
    #[test]
    fn a_whole_drill() {
        assert!(!super::rule(0));
    }
}
