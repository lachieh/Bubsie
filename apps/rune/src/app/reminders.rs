use chrono::TimeDelta;

use super::State;
use crate::model::{Event, Id, Instant, Kind, Reminder};

impl Reminder {
    pub const KINDS: [Kind; 4] = [Kind::Feed, Kind::Pump, Kind::Diaper, Kind::Sleep];
    pub const STEP: u16 = 15;
    pub const MAX: u16 = 24 * 60;

    pub fn interval(self) -> TimeDelta {
        TimeDelta::minutes(i64::from(self.minutes))
    }

    pub fn due(self, kind: Kind, events: &[Event], now: Instant) -> Option<Instant> {
        if !self.enabled || !Self::KINDS.contains(&kind) {
            return None;
        }
        let mut latest = None;
        for event in events
            .iter()
            .filter(|e| e.kind() == kind && e.started_at <= now)
        {
            // Starting a timer withdraws the previous reminder, even while paused.
            if event.active_timer() {
                return None;
            }
            let end = event.effective_end()?;
            if end <= now {
                let anchor = if kind == Kind::Sleep {
                    end
                } else {
                    event.started_at
                };
                latest = latest.max(Some(anchor));
            }
        }
        latest?.checked_add_signed(self.interval())
    }
}

impl State {
    pub fn reminder(&self, baby: Id, kind: Kind) -> Reminder {
        let mut rule = self
            .journal
            .prefs
            .reminders
            .get(&baby)
            .and_then(|rules| rules.get(&kind))
            .copied()
            .unwrap_or(Reminder {
                enabled: false,
                minutes: 120,
            });
        rule.minutes = rule.minutes.clamp(Reminder::STEP, Reminder::MAX);
        rule
    }

    pub fn set_reminder(&mut self, baby: Id, kind: Kind, mut rule: Reminder) {
        if !Reminder::KINDS.contains(&kind) || self.baby().is_none_or(|b| b.id != baby) {
            return;
        }
        rule.minutes = rule.minutes.clamp(Reminder::STEP, Reminder::MAX);
        self.preferences(|prefs| {
            prefs.reminders.entry(baby).or_default().insert(kind, rule);
        });
    }

    #[cfg(any(target_os = "ios", target_os = "android", test))]
    pub(super) fn reminder_snapshot(&self) -> serde_json::Value {
        let mut items = serde_json::Map::new();
        let mut enabled = false;
        if let Some(profile) = &self.journal.profile {
            for baby in &profile.my_babies {
                if self.timer_gaps.get(&baby.id) == Some(&super::TimerGap::Denied)
                    || !self.journal.prefs.reminders.contains_key(&baby.id)
                {
                    continue;
                }
                let Some(scope) = self.scope(baby) else {
                    continue;
                };
                let events = self
                    .journal
                    .visible(baby.id, &self.journal.recent[&baby.id]);
                for kind in Reminder::KINDS {
                    let rule = self.reminder(baby.id, kind);
                    enabled |= rule.enabled;
                    if let Some(due) = rule.due(kind, &events, self.now) {
                        // The OS uses the device clock. Keep the same deadline after it
                        // passes so a sync cannot cancel a delivery delayed by the OS.
                        let at = due
                            .timestamp_millis()
                            .saturating_sub(self.journal.clock_offset_ms);
                        items.insert(format!("{scope}/{}", kind.key()), at.into());
                    }
                }
            }
        }
        serde_json::json!({"items":items, "enabled":enabled, "silent":self.journal.prefs.night_mode})
    }
}
