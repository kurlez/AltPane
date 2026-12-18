use super::Load;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy)]
pub(super) struct Process {
    pub born: u64,
    pub ticks: u64,
    pub bytes: u64,
}

#[derive(Default)]
pub(super) struct Snapshot {
    // GetSystemTimes reports the sum over processors, including idle.
    pub total: u64,
    pub idle: u64,
    pub processes: HashMap<u32, Process>,
}

impl Snapshot {
    fn percent(&self, old: &Self, ticks: u64) -> f32 {
        if old.total == 0 || self.total <= old.total {
            return 0.0;
        }
        (100.0 * ticks as f64 / (self.total - old.total) as f64).min(100.0) as f32
    }

    pub fn cpu(&self, old: &Self) -> f32 {
        let busy = self.total.saturating_sub(self.idle);
        self.percent(old, busy.saturating_sub(old.total.saturating_sub(old.idle)))
    }

    // Start all visible roots as visited. A child with its own window owns
    // its own helpers, and a recycled PID cannot cause a cycle or a CPU spike.
    pub fn sample(
        &mut self,
        old: &Self,
        roots: &[u32],
        children: &HashMap<u32, Vec<u32>>,
        mut read: impl FnMut(u32) -> Option<Process>,
    ) -> HashMap<u32, Load> {
        let mut seen: HashSet<u32> = roots.iter().copied().collect();
        let mut stack = Vec::new();
        let mut loads = HashMap::new();
        for &root in roots {
            if root == 0 || self.processes.contains_key(&root) {
                continue;
            }
            let (mut ticks, mut bytes) = (0_u64, 0_u64);
            stack.push((root, 0));
            while let Some((pid, parent_birth)) = stack.pop() {
                let Some(p) = read(pid) else { continue };
                if p.born < parent_birth {
                    continue;
                }
                self.processes.insert(pid, p);
                if let Some(prior) = old.processes.get(&pid)
                    && prior.born == p.born
                {
                    ticks = ticks.saturating_add(p.ticks.saturating_sub(prior.ticks));
                }
                bytes = bytes.saturating_add(p.bytes);
                if let Some(kids) = children.get(&pid) {
                    for &child in kids {
                        if child != 0 && seen.insert(child) {
                            stack.push((child, p.born));
                        }
                    }
                }
            }
            if self.processes.contains_key(&root) {
                loads.insert(
                    root,
                    Load {
                        cpu: self.percent(old, ticks),
                        mb: bytes / (1024 * 1024),
                    },
                );
            }
        }
        loads
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(born: u64, ticks: u64) -> Process {
        Process {
            born,
            ticks,
            bytes: 1024 * 1024,
        }
    }

    #[test]
    fn nested_visible_roots_own_separate_descendants_and_cpu() {
        let tree = [(1, vec![2, 3, 2]), (2, vec![4]), (3, vec![1])].into();
        let mut a = Snapshot {
            total: 100,
            idle: 30,
            ..Default::default()
        };
        let loads = a.sample(&Snapshot::default(), &[1, 2, 1], &tree, |pid| {
            Some(sample(pid as u64, 5))
        });
        assert_eq!(loads[&1].mb, 2);
        assert_eq!(loads[&2].mb, 2);
        assert_eq!(loads[&1].cpu, 0.0);
        let mut b = Snapshot {
            total: 200,
            idle: 90,
            ..Default::default()
        };
        let loads = b.sample(&a, &[2, 1], &tree, |pid| Some(sample(pid as u64, 15)));
        assert_eq!(b.cpu(&a), 40.0);
        assert_eq!(loads[&1].cpu, 20.0);
        assert_eq!(loads[&2].cpu, 20.0);
    }

    #[test]
    fn no_load_leaks_across_recycled_pids_or_stale_parent_links() {
        let tree = [(1, vec![2, 3])].into();
        let old = Snapshot {
            total: 100,
            idle: 30,
            processes: [(1, sample(1, 1))].into(),
        };
        let mut now = Snapshot {
            total: 200,
            idle: 30,
            ..Default::default()
        };
        let loads = now.sample(&old, &[1], &tree, |pid| match pid {
            1 => Some(sample(5, 1000)),
            2 => Some(sample(4, 10)),
            _ => None,
        });
        assert_eq!(loads[&1].cpu, 0.0);
        assert_eq!(loads[&1].mb, 1);
    }
}
