pub fn append(line: &str) -> std::io::Result<()> {
    std::fs::write("journal", line)
}

#[cfg(test)]
mod tests {
    #[test]
    fn writes_the_file() {
        super::append("x").unwrap();
    }
}
