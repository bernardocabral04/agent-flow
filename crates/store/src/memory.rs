//! Giving freed memory back to the system (RS-9; ticket 35).
//!
//! glibc's malloc keeps what a process frees: a freed page under the top of
//! the heap stays resident until `malloc_trim` hands it back. A Legacy
//! effort's compile allocates many times what it keeps (its largest journal
//! took 46 MB to keep a row of a few kB), so after one the daemon held the
//! peak for good: 70 MB of heap with 19 MB in use, measured on the live
//! Instance's data. [`release_freed`] is called where such a peak ends:
//! after each read of a Legacy effort (`crate::legacy`), and by the daemon
//! after each compile on its blocking pool (an effort's model, home, a
//! room's view, a watchdog pass) and again once a read's answer is written
//! out and its model dropped (ticket 41). Each is the end of a request, a T3 push
//! or a file-system event's work, never a timer (RS-8), and a walk of the
//! allocator's free lists is small beside the compile it follows.
//!
//! `malloc_trim` is glibc's, so the call is built only for Linux with
//! glibc; elsewhere (macOS, musl) [`release_freed`] does nothing, and the
//! allocator there returns freed pages itself or is not measured (RS-9's
//! figure is the box's).

/// Hands every freed page the allocator holds back to the system.
pub fn release_freed() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        // Its result says only whether any page went back.
        let _ = malloc_trim(0);
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[allow(
    unsafe_code,
    reason = "ticket 35: malloc_trim has no safe binding in the tree; the block declares one function and marks it safe to call"
)]
unsafe extern "C" {
    /// glibc's `malloc_trim(3)`: releases free memory from the heap, keeping
    /// `pad` bytes at its top. It takes the allocator's own locks and reads
    /// no caller memory, so any call is sound.
    safe fn malloc_trim(pad: usize) -> i32;
}
