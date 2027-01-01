use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

const WARMUP: Duration = Duration::from_secs(30);
const COOLDOWN: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(crate) struct CountGate {
    pub(crate) entries: HashMap<String, CountBaseline>,
}
pub(crate) struct CountBaseline {
    count: u32,
    ready: Instant,
    last_alert: Option<Instant>,
}
impl CountGate {
    pub(crate) fn observe(&mut self, id: &str, count: u32, allowed: bool, now: Instant) -> bool {
        let Some(entry) = self.entries.get_mut(id) else {
            self.entries.insert(
                id.into(),
                CountBaseline {
                    count,
                    ready: now + WARMUP,
                    last_alert: None,
                },
            );
            return false;
        };
        let increased = count > entry.count;
        entry.count = count; // Also advance while disabled/DND, preventing a backlog on enable.
        if !allowed
            || !increased
            || now < entry.ready
            || entry
                .last_alert
                .is_some_and(|last| now.duration_since(last) < COOLDOWN)
        {
            return false;
        }
        entry.last_alert = Some(now);
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_backlog_decreases_and_unchanged_titles_are_silent() {
        let mut gate = CountGate::default();
        let now = Instant::now();
        let id = "account";
        assert!(!gate.observe(id, 5, true, now));
        assert!(!gate.observe(id, 7, true, now + Duration::from_secs(5)));
        assert!(!gate.observe(id, 7, true, now + Duration::from_secs(35)));
        assert!(!gate.observe(id, 4, true, now + Duration::from_secs(36)));
        assert!(gate.observe(id, 5, true, now + Duration::from_secs(37)));
        assert!(!gate.observe(id, 6, true, now + Duration::from_secs(38)));
        assert!(gate.observe(id, 7, true, now + Duration::from_secs(48)));
    }
    #[test]
    fn disabled_or_dnd_observations_do_not_replay_on_enable() {
        let mut gate = CountGate::default();
        let now = Instant::now();
        assert!(!gate.observe("a", 0, true, now));
        assert!(!gate.observe("a", 1, false, now + Duration::from_secs(40)));
        assert!(!gate.observe("a", 1, true, now + Duration::from_secs(50)));
        assert!(gate.observe("a", 2, true, now + Duration::from_secs(60)));
        assert!(!gate.observe("b", 9, true, now + Duration::from_secs(60)));
    }
}
