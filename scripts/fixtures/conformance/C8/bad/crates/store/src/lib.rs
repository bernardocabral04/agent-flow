pub mod journal_write;

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test helpers")]
pub(crate) mod testing {
    pub fn temp_home() {}
}
