//! The daemon's clock and its named deadlines (RS-8; ownership decision C4).
//!
//! The daemon acts only on a T3 push, a file-system event or a request; a
//! timer exists only for a named deadline (a ring, Drill late, an
//! Emergency, a session expiry, the T3 reconnect backoff, the token renewal,
//! the PR check, a device's quiet hours ending, a drill threshold). Each is
//! armed here by the module that owns it, under a name of its choosing
//! (`pr-check:<effort>`), at a moment that module computes from a named
//! `const Duration` of its own. Arming a name that is armed replaces it.
//!
//! **The clock.** [`Deadlines::now`] is the Instance's time (`Instance::now`):
//! the system's, or on a test instance that names one, the test clock's
//! file, read at every call. On the system clock a deadline fires from a
//! tokio timer. On a test clock time moves only when a test writes the file,
//! and the daemon sees it move only when asked: [`Deadlines::wake`] re-reads
//! the clock, fires every deadline now due and waits for their `fire`s. The
//! local socket's `ping` calls it on a test instance alone, which is how
//! `seam1/support/clock.rs` drives the clock; nothing polls the file. On a
//! live instance a `ping` never calls it: deadlines fire from their timers.
//!
//! A deadline fires once: it is removed, one `deadline fired` line is
//! logged with its name, and its `fire` runs as its own task (RS-6) with the
//! [`Daemon`].

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use agent_flow_schema::vocab::EpochMs;
use agent_flow_store::instance::Instance;
use tokio::sync::Notify;

use crate::{Daemon, StartError};

/// What a deadline runs when it fires.
type Fire = Box<dyn FnOnce(Arc<Daemon>) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send>;

/// One armed deadline.
struct Armed {
    at: EpochMs,
    fire: Fire,
}

/// The clock and every armed deadline.
pub struct Deadlines {
    instance: Instance,
    armed: Mutex<BTreeMap<String, Armed>>,
    /// The last good reading, for a test clock that cannot be read.
    last: Mutex<EpochMs>,
    changed: Notify,
    daemon: OnceLock<Weak<Daemon>>,
}

impl std::fmt::Debug for Deadlines {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let armed: Vec<(String, EpochMs)> = self
            .lock()
            .iter()
            .map(|(name, armed)| (name.clone(), armed.at))
            .collect();
        f.debug_struct("Deadlines").field("armed", &armed).finish()
    }
}

impl Deadlines {
    /// The clock of this Instance, with nothing armed. Refuses a test clock
    /// it cannot read.
    pub fn new(instance: &Instance) -> Result<Deadlines, StartError> {
        let now = instance
            .now()
            .map_err(|err| StartError::new("deadlines", err.to_string()))?;
        Ok(Deadlines {
            instance: instance.clone(),
            armed: Mutex::new(BTreeMap::new()),
            last: Mutex::new(epoch_ms(now)),
            changed: Notify::new(),
            daemon: OnceLock::new(),
        })
    }

    /// Gives the deadlines the daemon their `fire` runs with. `run` calls it
    /// once, before anything is served.
    pub(crate) fn bind(&self, daemon: &Arc<Daemon>) {
        let _ = self.daemon.set(Arc::downgrade(daemon));
    }

    /// Now, on the Instance's clock. A test clock that cannot be read is
    /// logged and its last good reading kept.
    pub fn now(&self) -> EpochMs {
        let mut last = self
            .last
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match self.instance.now() {
            Ok(now) => *last = epoch_ms(now),
            Err(err) => tracing::warn!(error = %err, "the clock kept its last reading"),
        }
        *last
    }

    /// Arms the deadline `name` to fire at `at`, replacing any armed under
    /// that name. A moment already past fires at the next [`Deadlines::wake`]
    /// or timer turn.
    pub fn arm<F, Fut>(&self, name: impl Into<String>, at: EpochMs, fire: F)
    where
        F: FnOnce(Arc<Daemon>) -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let fire: Fire = Box::new(move |daemon| Box::pin(fire(daemon)));
        self.lock().insert(name.into(), Armed { at, fire });
        self.changed.notify_one();
    }

    /// Arms the deadline `name` to fire `after` from now.
    pub fn arm_after<F, Fut>(&self, name: impl Into<String>, after: Duration, fire: F)
    where
        F: FnOnce(Arc<Daemon>) -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let at = later(self.now(), after);
        self.arm(name, at, fire);
    }

    /// Cancels the deadline `name`; whether one was armed.
    pub fn cancel(&self, name: &str) -> bool {
        let was = self.lock().remove(name).is_some();
        if was {
            self.changed.notify_one();
        }
        was
    }

    /// When the deadline `name` fires, if armed.
    pub fn armed(&self, name: &str) -> Option<EpochMs> {
        self.lock().get(name).map(|armed| armed.at)
    }

    /// Re-reads the clock, fires every deadline now due, and returns once
    /// each `fire` has finished (a panicking one ends only its task). Called
    /// on a request: the socket's `ping`, on a test instance alone.
    pub async fn wake(&self) {
        let fired = self.fire_due();
        self.changed.notify_one();
        for task in fired {
            let _ = task.await;
        }
    }

    /// Fires every deadline due now, earliest first, each as its own task.
    fn fire_due(&self) -> Vec<tokio::task::JoinHandle<()>> {
        let now = self.now();
        let due: Vec<(String, Armed)> = {
            let mut armed = self.lock();
            let mut names: Vec<(EpochMs, String)> = armed
                .iter()
                .filter(|(_, deadline)| deadline.at <= now)
                .map(|(name, deadline)| (deadline.at, name.clone()))
                .collect();
            names.sort();
            names
                .into_iter()
                .filter_map(|(_, name)| armed.remove(&name).map(|deadline| (name, deadline)))
                .collect()
        };
        let daemon = self.daemon.get().and_then(Weak::upgrade);
        let mut fired = Vec::new();
        for (name, deadline) in due {
            tracing::info!(name = %name, "deadline fired");
            if let Some(daemon) = &daemon {
                fired.push(crate::spawn_task((deadline.fire)(Arc::clone(daemon))));
            }
        }
        fired
    }

    /// The earliest armed moment.
    fn next(&self) -> Option<EpochMs> {
        self.lock().values().map(|armed| armed.at).min()
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Armed>> {
        self.armed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// The timer: on the system clock it sleeps until the earliest deadline
/// (or until one is armed or cancelled) and fires what is due. On a test
/// clock it only waits: [`Deadlines::wake`] fires.
pub async fn serve(daemon: Arc<Daemon>) {
    let deadlines = &daemon.deadlines;
    let test_clock = daemon.instance.test_clock().is_some();
    loop {
        let changed = deadlines.changed.notified();
        match deadlines.next() {
            Some(at) if !test_clock => {
                let left = Duration::from_millis(at.0.saturating_sub(deadlines.now().0));
                tokio::select! {
                    () = tokio::time::sleep(left) => {}
                    () = changed => {}
                }
            }
            _ => changed.await,
        }
        if !test_clock {
            // Each fire runs on as its own task; the timer does not wait.
            drop(deadlines.fire_due());
        }
    }
}

/// `at` plus `after`, saturating.
pub fn later(at: EpochMs, after: Duration) -> EpochMs {
    let after = u64::try_from(after.as_millis()).unwrap_or(u64::MAX);
    EpochMs(at.0.saturating_add(after))
}

/// A system time as epoch milliseconds; before the epoch reads 0.
pub fn epoch_ms(time: SystemTime) -> EpochMs {
    let millis = time
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_millis())
        .unwrap_or(0);
    EpochMs(u64::try_from(millis).unwrap_or(u64::MAX))
}
