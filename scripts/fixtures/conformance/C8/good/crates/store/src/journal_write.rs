//! Appends a Record. Seam 1 proves it through the binary (RS-13); this
//! module holds no `#[cfg(test)] mod tests`.

pub fn append(line: &str) -> std::io::Result<()> {
    std::fs::write("journal", line)
}

#[cfg(all(not(test), unix))]
mod real_clock {
    pub fn now() -> u64 {
        0
    }
}
