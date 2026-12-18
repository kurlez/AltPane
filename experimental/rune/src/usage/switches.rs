//! Short-lived Alt+Tab history. Window identities stay in memory and are
//! independent of the persisted, per-application focus minutes.
use std::time::{Duration, Instant};

type Window = (isize, u32);
const PAIR_SPAN: Duration = Duration::from_secs(60);
const BREAK: Duration = Duration::from_secs(15);

#[derive(Clone, Copy)]
struct Visit {
    id: Window,
    at: Instant,
}

#[derive(Default)]
pub(super) struct Switches {
    // Four alternating activations, one interruption and one return.
    visits: Vec<Visit>,
}

impl Switches {
    pub(super) fn note(&mut self, id: Window, at: Instant) {
        if self.visits.last().is_some_and(|v| v.id == id || v.at > at) {
            // Reopening or cancelling the switcher must not restart a visit.
            return;
        }
        if self.visits.len() == 6 {
            self.visits.remove(0);
        }
        self.visits.push(Visit { id, at });
    }

    pub(super) fn target(&self, current: Window, now: Instant) -> Option<Window> {
        if self.visits.last()?.id != current {
            return None;
        }
        // Prefer the newest complete alternation. Choosing C again after
        // returning to B can form B-C-B-C and immediately supersede A-B.
        for start in (0..=self.visits.len().checked_sub(4)?).rev() {
            let [a, b, a2, b2, rest @ ..] = &self.visits[start..] else {
                continue;
            };
            if a.id != a2.id
                || b.id != b2.id
                || b2.at.duration_since(a.at) > PAIR_SPAN
                || now.saturating_duration_since(b2.at) > PAIR_SPAN
            {
                continue;
            }
            let partner = |id| {
                if id == a.id {
                    Some(b.id)
                } else if id == b.id {
                    Some(a.id)
                } else {
                    None
                }
            };
            match rest {
                [] => return Some(a.id),
                [c] if partner(c.id).is_none() && now.saturating_duration_since(c.at) <= BREAK => {
                    return Some(b.id);
                }
                [c, back] if partner(c.id).is_none() && back.at.duration_since(c.at) <= BREAK => {
                    return partner(back.id);
                }
                _ => {}
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Two different Explorer windows in the same process.
    const A: Window = (1, 42);
    const B: Window = (2, 42);
    const C: Window = (3, 51);
    const D: Window = (4, 72);

    fn trace(ids: &[Window]) -> (Switches, Instant) {
        let mut switches = Switches::default();
        let mut now = Instant::now();
        for &id in ids {
            switches.note(id, now);
            now += Duration::from_millis(100);
        }
        (switches, now)
    }

    #[test]
    fn quick_interrupt_returns_to_anchor_then_partner() {
        let (mut s, now) = trace(&[A, B, A, B, A, C]);
        assert_eq!(s.target(C, now), Some(A));
        s.note(A, now);
        assert_eq!(s.target(A, now), Some(B));
        s.note(B, now);
        // The normal MRU order now has A next. No more override is needed.
        assert_eq!(s.target(B, now), None);
        assert_eq!(s.visits.len(), 6);
    }

    #[test]
    fn duplicate_focus_does_not_extend_the_break_and_late_events_cannot_reorder_it() {
        let (mut s, now) = trace(&[A, B, A, B]);
        s.note(C, now);
        s.note(D, now - Duration::from_millis(1));
        s.note(C, now + Duration::from_secs(14));
        assert_eq!(s.target(C, now + BREAK), Some(B));
        let late = now + BREAK + Duration::from_millis(1);
        assert_eq!(s.target(C, late), None);
        s.note(B, late);
        assert_eq!(s.target(B, late), None);
    }

    #[test]
    fn a_second_visit_to_c_supersedes_the_old_pair() {
        let (mut s, now) = trace(&[A, B, A, B, C, B]);
        assert_eq!(s.target(B, now), Some(A));
        s.note(C, now);
        assert_eq!(s.target(C, now), Some(B));
        s.note(B, now);
        assert_eq!(s.target(B, now), Some(C));
    }

    #[test]
    fn one_round_trip_reused_handle_or_two_interruptions_never_qualify() {
        for ids in [
            &[A, B, A][..],
            &[A, B, A, (2, 43)],
            &[A, B, A, B, C, D, B],
            &[A, B, C, A, B, C],
        ] {
            let (s, now) = trace(ids);
            assert_eq!(s.target(*ids.last().unwrap(), now), None);
        }
    }

    #[test]
    fn pairing_has_both_a_learning_window_and_an_expiry() {
        let mut s = Switches::default();
        let start = Instant::now();
        for (i, id) in [A, B, A, B].into_iter().enumerate() {
            s.note(id, start + Duration::from_secs(20 * i as u64));
        }
        assert_eq!(s.target(B, start + PAIR_SPAN), Some(A));
        assert_eq!(
            s.target(B, start + PAIR_SPAN * 2 + Duration::from_secs(1)),
            None
        );
        let later = start + Duration::from_secs(81);
        s.note(A, later);
        assert_eq!(s.target(A, later), None);
    }
}
