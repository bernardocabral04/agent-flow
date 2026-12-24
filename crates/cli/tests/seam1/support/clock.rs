//! The test clock (ownership decisions C4, O7): a file holding epoch
//! milliseconds, which the test instance names as `AGENT_FLOW_TEST_CLOCK`
//! and the binary and the daemon read at every `Instance::now`.
//!
//! The daemon sees the clock move only when asked: [`wake`] pings its local
//! socket, and the `pong` comes after every deadline then due has fired and
//! finished its work (`crates/daemon/src/deadlines.rs`). So a test moves time with
//! `clock.advance(…)` and then `clock::wake(&fixture)`, or both at once:
//!
//! ```ignore
//! let fixture = Fixture::builder().with(clock::install).build();
//! let daemon = fixture.daemon();
//! fixture.get::<TestClock>().advance_and_wake(&fixture, Duration::from_secs(600));
//! ```

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use agent_flow_store::instance::var;

use crate::fixture::{Fixture, Setup};

/// The clock's first reading: 2025-12-12, 00:40 UTC.
pub const T0: u64 = 1_765_500_000_000;

/// How long [`wake`] waits for the daemon's `pong`: past a fired
/// deadline's own work (a program fake's call, a push to a fake endpoint).
pub const WAKE_WAIT: Duration = Duration::from_secs(30);

/// A fixture's test clock.
#[derive(Debug, Clone)]
pub struct TestClock {
    path: PathBuf,
}

/// The fixture helper: a clock at [`T0`], named by the test instance.
pub fn install(setup: &mut Setup<'_>) -> TestClock {
    let path = setup.dir("clock").join("now");
    let clock = TestClock { path };
    clock.set(T0);
    setup.env(var::TEST_CLOCK, clock.path.display().to_string());
    clock
}

impl TestClock {
    /// The clock's file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The clock's reading, in epoch milliseconds.
    pub fn now(&self) -> u64 {
        std::fs::read_to_string(&self.path)
            .expect("the test clock")
            .trim()
            .parse()
            .expect("the test clock holds epoch milliseconds")
    }

    /// Sets the clock. The file is replaced whole, so no reader sees half of it.
    pub fn set(&self, millis: u64) {
        let next = self.path.with_extension("next");
        std::fs::write(&next, millis.to_string()).expect("the test clock");
        std::fs::rename(&next, &self.path).expect("the test clock");
    }

    /// Moves the clock on by `by`.
    pub fn advance(&self, by: Duration) {
        let by = u64::try_from(by.as_millis()).expect("a duration in milliseconds");
        self.set(self.now() + by);
    }

    /// Moves the clock on by `by`, then wakes the fixture's daemon.
    pub fn advance_and_wake(&self, fixture: &Fixture, by: Duration) {
        self.advance(by);
        wake(fixture);
    }
}

/// Pings the fixture's daemon, which re-reads the clock and fires every
/// deadline due before it answers. Fails the test without a `pong`.
pub fn wake(fixture: &Fixture) {
    let socket = fixture.instance().local_socket();
    let mut stream = UnixStream::connect(&socket).expect("the daemon's local socket");
    stream
        .set_read_timeout(Some(WAKE_WAIT))
        .expect("a read timeout");
    stream
        .write_all(b"{\"op\":\"ping\"}\n")
        .expect("the ping is sent");
    let mut answer = String::new();
    BufReader::new(stream)
        .read_line(&mut answer)
        .expect("the daemon answers the ping");
    assert!(
        answer.contains("\"kind\":\"pong\""),
        "the daemon answered the ping with {answer}"
    );
}
