//! The key while the app holds it: forgotten after a quarter of an hour
//! without use, and on request.

use std::time::{Duration, Instant};

use crate::ApiKey;

/// How long the key is held without the owner using it.
pub const IDLE_LOCK: Duration = Duration::from_secs(15 * 60);

/// The key while the app holds it. It is wiped from memory when the
/// session locks or ends.
#[derive(Debug)]
pub struct Session {
    key: Option<ApiKey>,
    /// Whether the key is in the key file, so the passphrase can bring
    /// it back; otherwise locking forgets it for good.
    saved: bool,
    last_used: Instant,
}

impl Session {
    pub fn locked(saved: bool, now: Instant) -> Self {
        Self {
            key: None,
            saved,
            last_used: now,
        }
    }

    pub fn unlock(&mut self, key: ApiKey, saved: bool, now: Instant) {
        self.key = Some(key);
        self.saved = saved;
        self.last_used = now;
    }

    /// Forgets the key.
    pub fn lock(&mut self) {
        self.key = None;
    }

    /// Forgets the key and that one was ever saved, as when the owner
    /// removes the key file.
    pub fn forget(&mut self) {
        self.key = None;
        self.saved = false;
    }

    pub fn is_unlocked(&self) -> bool {
        self.key.is_some()
    }

    /// Whether the key is in the key file.
    pub fn is_saved(&self) -> bool {
        self.saved
    }

    /// The key was used, or the owner did something that needs it; the
    /// idle time starts again.
    pub fn touch(&mut self, now: Instant) {
        self.last_used = now;
    }

    /// Locks the session if it has been idle too long, returning whether
    /// it did.
    pub fn lock_if_idle(&mut self, now: Instant) -> bool {
        if self.key.is_some() && now.saturating_duration_since(self.last_used) >= IDLE_LOCK {
            self.lock();
            return true;
        }
        false
    }

    /// The key, while unlocked and not idle too long. Asking for it
    /// counts as using it.
    pub fn key(&mut self, now: Instant) -> Option<&ApiKey> {
        self.lock_if_idle(now);
        if self.key.is_some() {
            self.last_used = now;
        }
        self.key.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> ApiKey {
        ApiKey::new("sk-ant-TESTONLY".into()).unwrap()
    }

    #[test]
    fn the_key_is_forgotten_after_fifteen_idle_minutes() {
        let start = Instant::now();
        let mut session = Session::locked(true, start);
        assert!(!session.lock_if_idle(start + IDLE_LOCK));
        session.unlock(key(), true, start);
        let almost = start + IDLE_LOCK - Duration::from_secs(1);
        assert!(!session.lock_if_idle(almost));
        session.touch(almost);
        assert!(!session.lock_if_idle(start + IDLE_LOCK));
        assert!(session.lock_if_idle(almost + IDLE_LOCK));
        assert!(!session.is_unlocked());
        assert!(session.key(almost + IDLE_LOCK).is_none());
        assert!(session.is_saved());
    }

    #[test]
    fn a_key_asked_for_too_late_is_not_given() {
        // Even if nothing checked the clock in between.
        let start = Instant::now();
        let mut session = Session::locked(false, start);
        session.unlock(key(), false, start);
        assert!(session.key(start + IDLE_LOCK).is_none());
        assert!(!session.is_unlocked());
    }

    #[test]
    fn using_the_key_keeps_it() {
        let start = Instant::now();
        let mut session = Session::locked(true, start);
        session.unlock(key(), true, start);
        let step = IDLE_LOCK - Duration::from_secs(1);
        for n in 1..=5 {
            assert!(session.key(start + step * n).is_some());
        }
    }

    #[test]
    fn a_clock_that_steps_back_does_not_unlock_or_crash() {
        let start = Instant::now() + IDLE_LOCK;
        let mut session = Session::locked(true, start);
        session.unlock(key(), true, start);
        assert!(!session.lock_if_idle(start - IDLE_LOCK));
        assert!(session.is_unlocked());
    }

    #[test]
    fn locking_and_forgetting() {
        let now = Instant::now();
        let mut session = Session::locked(true, now);
        session.unlock(key(), true, now);
        session.lock();
        assert!(session.key(now).is_none());
        assert!(session.is_saved());
        session.unlock(key(), true, now);
        session.forget();
        assert!(session.key(now).is_none());
        assert!(!session.is_saved());
    }

    #[test]
    fn the_session_never_prints_its_key() {
        let mut session = Session::locked(false, Instant::now());
        session.unlock(key(), false, Instant::now());
        assert!(!format!("{session:?}").contains("TESTONLY"));
    }
}
