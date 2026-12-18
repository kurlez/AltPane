//! Load data is collected only for a visible list. Focus history is separate:
//! Windows sends a notification when the foreground changes, even while hidden.

use std::collections::HashMap;

#[derive(Default, Clone, Debug)]
pub struct Report {
    pub cpu: f32,
    pub ram: f32,
    pub processes: HashMap<u32, Load>,
    pub minutes: HashMap<String, f64>,
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Load {
    pub cpu: f32,
    pub mb: u64,
}

#[cfg(any(windows, test))]
mod history;
#[cfg(any(windows, test))]
mod load;
#[cfg(windows)]
mod platform;
#[cfg(any(windows, test))]
mod switches;
#[cfg(windows)]
pub use platform::Sampler;

// Deterministic fixture values for the portable UI preview. Do not start a
// timer, read the host's process list or create any user files during tests.
#[cfg(not(windows))]
pub struct Sampler(Box<dyn Fn(Report) + Send>);

#[cfg(not(windows))]
impl Sampler {
    pub fn new(f: impl Fn(Report) + Send + 'static) -> Self {
        Self(Box::new(f))
    }

    pub fn minutes(&self) -> HashMap<String, f64> {
        [("code".into(), 85.0), ("explorer".into(), 32.0)].into()
    }

    pub fn watch(&self, rows: &[crate::model::Entry]) {
        if rows.is_empty() {
            return;
        }
        let processes = rows
            .iter()
            .map(|e| {
                (
                    e.pid,
                    Load {
                        cpu: (e.pid % 7) as f32,
                        mb: 80 + u64::from(e.pid % 20) * 24,
                    },
                )
            })
            .collect();
        (self.0)(Report {
            cpu: 12.0,
            ram: 46.0,
            processes,
            minutes: self.minutes(),
        });
    }
}
