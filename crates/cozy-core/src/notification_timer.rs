//! `src/components/notificationTimer.ts` is pure `setTimeout` plumbing (reset-on-reschedule, clear on unmount).
//! There is no game logic to move: a timer handle is a host/event-loop concept, so the TS file stays as input glue.
//! This module only documents the contract the TS tests pin: scheduling replaces the previous handle, so a
//! single pending hide exists at a time.

/// Models "at most one pending hide": scheduling replaces the pending one; clear drops it; `advance` fires it.
#[derive(Debug, Default)]
pub struct NotificationTimer {
    pending: Option<f64>,
}

impl NotificationTimer {
    pub fn schedule(&mut self, now_ms: f64, duration_ms: f64) {
        self.pending = Some(now_ms + duration_ms);
    }

    pub fn clear(&mut self) {
        self.pending = None;
    }

    pub fn timer_count(&self) -> usize {
        usize::from(self.pending.is_some())
    }

    /// Returns true when the hide fires at `now_ms`.
    pub fn advance_to(&mut self, now_ms: f64) -> bool {
        match self.pending {
            Some(at) if now_ms >= at => {
                self.pending = None;
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rapid_reschedule_keeps_only_the_latest() {
        let mut t = NotificationTimer::default();
        t.schedule(0.0, 2000.0);
        t.schedule(0.0, 2000.0);
        assert_eq!(t.timer_count(), 1);
        assert!(!t.advance_to(1999.0));
        assert!(t.advance_to(2000.0));
        assert_eq!(t.timer_count(), 0);
    }

    #[test]
    fn clear_prevents_the_hide() {
        let mut t = NotificationTimer::default();
        t.schedule(0.0, 2000.0);
        t.clear();
        assert!(!t.advance_to(2000.0));
        assert_eq!(t.timer_count(), 0);
    }
}
