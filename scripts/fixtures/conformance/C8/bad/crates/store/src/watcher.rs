pub fn watch() {}

#[cfg(any(test, feature = "fixtures"))]
// helpers the Seam 1 fixture also builds
mod fixtures {
    pub fn home() {}
}

#[cfg(test)] mod inline_tests {}
