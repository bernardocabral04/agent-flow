//! Seam 1's helpers beyond the fixture, one module each (ownership decision
//! O7). Each is a fixture builder helper (`Fixture::builder().with(…)`) or a
//! set of functions an area calls. A later ticket fills its own module and
//! never edits this file.

pub mod clock;
pub mod device_key;
pub mod frames;
pub mod programs;
pub mod push_fakes;
pub mod whois;
