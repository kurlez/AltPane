use std::collections::HashMap;
use std::time::{Duration, Instant};

const HALF_LIFE: Duration = Duration::from_secs(7 * 86_400);
const MAX_APPS: usize = 128;

fn decay(age: Duration) -> f64 {
    (-age.as_secs_f64() / HALF_LIFE.as_secs_f64()).exp2()
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 1024
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
}

pub(super) struct History {
    scores: HashMap<String, f64>,
    updated: Instant,
    active: Option<(String, Instant)>,
    pub dirty: bool,
}

impl History {
    // Use wall time only to age scores between launches. While running we
    // measure durations on a monotonic clock, including the one-second dwell.
    pub fn load(data: &str, stamp: u64, now: Instant) -> Self {
        let mut scores = HashMap::new();
        let mut lines = data.lines();
        if let Some(saved) = lines
            .next()
            .and_then(|s| s.strip_prefix("v1\t")?.parse().ok())
        {
            let scale = decay(Duration::from_secs(stamp.saturating_sub(saved)));
            for line in lines.take(MAX_APPS) {
                let Some((name, value)) = line.split_once('\t') else {
                    continue;
                };
                if let Ok(n) = value.parse::<f64>()
                    && (0.0..=1_000_000.0).contains(&n)
                    && valid_name(name)
                {
                    scores.insert(name.to_lowercase(), n * scale);
                }
            }
        }
        Self {
            scores,
            updated: now,
            active: None,
            dirty: false,
        }
    }

    pub fn minutes(&self, now: Instant) -> HashMap<String, f64> {
        let scale = decay(now.saturating_duration_since(self.updated));
        let mut scores = self.scores.clone();
        scores.values_mut().for_each(|m| *m *= scale);
        if let Some((name, start)) = &self.active {
            let elapsed = now.saturating_duration_since(*start);
            if elapsed >= Duration::from_secs(1) {
                *scores.entry(name.clone()).or_default() +=
                    (elapsed.as_secs_f64() / 60.0).min(480.0);
            }
        }
        if scores.len() > MAX_APPS
            && let Some((key, _)) = scores.iter().min_by(|a, b| a.1.total_cmp(b.1))
        {
            scores.remove(&key.clone());
        }
        scores
    }

    pub fn change(&mut self, name: Option<String>, now: Instant) {
        if self.active.as_ref().is_some_and(|(_, start)| {
            now.saturating_duration_since(*start) >= Duration::from_secs(1)
        }) {
            self.scores = self.minutes(now);
            self.updated = now;
            self.dirty = true;
        }
        self.active = name
            .filter(|s| valid_name(s))
            .map(|s| (s.to_lowercase(), now));
    }

    pub fn encode(&self, stamp: u64, now: Instant) -> Option<String> {
        if !self.dirty && self.active.is_none() {
            return None;
        }
        let mut data = format!("v1\t{stamp}\n");
        for (name, minutes) in self.minutes(now) {
            data.push_str(&format!("{name}\t{minutes:.6}\n"));
        }
        Some(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transient_windows_are_ignored_and_switches_do_not_credit_idle_time() {
        let start = Instant::now();
        let mut h = History::load("", 0, start);
        h.change(Some("Popup".into()), start);
        h.change(Some("CODE".into()), start + Duration::from_millis(200));
        let now = start + Duration::from_millis(60_200);
        assert_eq!(h.minutes(now)["code"], 1.0);
        h.change(None, now);
        assert_eq!(h.minutes(now), [("code".into(), 1.0)].into());
        let later = now + HALF_LIFE;
        assert_eq!(h.minutes(later)["code"], 0.5);
        let file = h.encode(100, now).unwrap();
        let loaded = History::load(&file, 100 + HALF_LIFE.as_secs(), later);
        assert_eq!(loaded.minutes(later)["code"], 0.5);
    }

    #[test]
    fn malformed_and_path_entries_are_discarded() {
        let now = Instant::now();
        let data = "v1\t100\ngood\t3.5\nnan\tNaN\nbad\t-1\npath/one\t1\n";
        let h = History::load(data, 60, now);
        assert_eq!(h.minutes(now), [("good".into(), 3.5)].into());
        assert!(h.encode(60, now).is_none());
    }
}
