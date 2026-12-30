use super::{Command, DENIED, Event, Id, Kind, ProfileRead, State, answer, json};

pub(super) struct Request {
    allowed: extern "C" fn(u64) -> bool,
    timer: Option<(Id, bool)>,
    pub(super) recent_unavailable: bool,
    pub(super) recent_confirmed: bool,
    pub(super) android_guard: Option<String>,
    #[cfg(any(test, all(target_os = "android", feature = "android-voice")))]
    pub(super) history: super::history::Read,
}

fn target(s: &State, action: &str) -> Option<(Id, bool)> {
    let kind = match action {
        "sleep" | "finishSleep" => Kind::Sleep,
        "breast" | "switch" | "finishFeed" => Kind::Feed,
        "pump" | "finishPump" => Kind::Pump,
        _ => return None,
    };
    s.events()
        .iter()
        .find(|event| event.kind() == kind && event.active_timer())
        .map(|event| (event.id, event.paused))
}

// Bind a confirmation to what was visible *before* recording or interpreting
// speech. Recheck after refresh, including a replacement or paused interval.
fn guard(s: &State, events: &[Event], action: &str) -> Option<String> {
    let family = s.journal.profile.as_ref()?.my_household.as_ref()?.id;
    let kind = match action {
        "sleep" | "finishSleep" => Kind::Sleep,
        "breast" | "switch" | "finishFeed" | "bottle" => Kind::Feed,
        "pump" | "finishPump" | "milk" => Kind::Pump,
        "diaper" => Kind::Diaper,
        _ => return Some(family.to_string()),
    };
    let latest = events.iter().find(|e| e.kind() == kind).map(|e| e.id);
    let active = s
        .timer(events, kind)
        .map(|e| (e.id, e.paused, e.started_at, e.ended_at, e.version));
    Some(json!([family, latest, active]).to_string())
}

#[cfg(any(test, all(target_os = "android", feature = "android-voice")))]
pub(in crate::app) fn android_snapshot(s: &State) -> serde_json::Value {
    // Null only means there is no child to ask about yet.
    if s.voice_off {
        return false.into();
    }
    let Some(scope) = super::verified_scope(s).filter(|_| s.ready()) else {
        return serde_json::Value::Null;
    };
    let events = s.events();
    let stamp = |action| guard(s, &events, action);
    let other_names: Vec<_> = s
        .journal
        .profile
        .iter()
        .flat_map(|p| p.my_babies.iter().chain(&p.archived_babies))
        .filter(|baby| Some(baby.id) != s.journal.selected)
        .map(|baby| &baby.name)
        .collect();
    json!({
        "scope": scope, "family": stamp("read"),
        "otherNames": other_names,
        "baby": s.baby().map(|b| &b.name), "night": s.journal.prefs.night_mode,
        "sleepActive": s.timer(&events, Kind::Sleep).is_some(),
        "sleep": stamp("sleep"), "feed": stamp("breast"),
        "pump": stamp("pump"), "diaper": stamp("diaper")
    })
}

impl Request {
    pub(super) fn new(allowed: extern "C" fn(u64) -> bool) -> Self {
        Self {
            allowed,
            timer: None,
            recent_unavailable: false,
            recent_confirmed: false,
            android_guard: None,
            #[cfg(any(test, all(target_os = "android", feature = "android-voice")))]
            history: Default::default(),
        }
    }

    pub(super) fn bind(&mut self, s: &State, action: &str) {
        self.timer = target(s, action);
    }

    pub(super) fn authorize(&self, command: &Command, s: &State) -> Result<bool, &'static str> {
        if !(self.allowed)(command.id) {
            return Err("Unlock your phone and check Bubsie before trying again.");
        }
        if s.busy()
            || command.profile == ProfileRead::Rejected
            || command.binding.is_none()
            || command.binding != command.binding(s)
        {
            return Err(DENIED);
        }
        let offline = self.recent_unavailable || command.profile != ProfileRead::Confirmed;
        let action = command.action.as_str();
        if let Some(expected) = &self.android_guard {
            if s.voice_off {
                return Err("Ask Bubsie is off. Turn it on in Bubsie’s settings.");
            }
            if offline || !self.recent_confirmed || s.selected_timer_gap().is_some() {
                return Err("Reconnect to Bubsie to verify access and refresh your logs.");
            }
            if guard(s, &s.events(), action).as_ref() != Some(expected) {
                return Err("The family or log changed. Check Bubsie before trying again.");
            }
        }
        Ok(offline)
    }

    pub(super) fn execute(&self, command: &Command, s: &mut State) -> String {
        let offline = match self.authorize(command, s) {
            Ok(offline) => offline,
            Err(reason) => return reason.into(),
        };
        let action = command.action.as_str();
        let value = &command.value;
        // Only successful answers and journal commits carry a spoken result.
        // Bridge errors remain failures, including a failed deferred save.
        match action {
            #[cfg(any(test, all(target_os = "android", feature = "android-voice")))]
            "lookup" if self.android_guard.is_some() => self.history.result(),
            "diaper" | "milk" | "bottle" | "sleep" | "pump" | "breast" | "finishSleep"
            | "switch" | "finishFeed" | "finishPump" => {
                if self.timer != target(s, action) {
                    return "The timer changed. Check Bubsie before trying again.".into();
                }
                // A retry gets a new request ID. A side switch closes one feed
                // and starts another at exactly the same time.
                let since = s.now - chrono::TimeDelta::seconds(10);
                if action == "switch"
                    && let Some((timer, false)) = self.timer
                {
                    let events = s.events();
                    if let Some(current) = events.iter().find(|event| event.id == timer)
                        && current.started_at >= since
                        && events.iter().any(|event| {
                            event.kind() == Kind::Feed && event.ended_at == Some(current.started_at)
                        })
                    {
                        return "Check the current side in Bubsie before switching again.".into();
                    }
                }
                let revision = s.revision;
                let result = s.selected_shortcut(action, value, offline, Some(since));
                if revision == s.revision {
                    return result;
                }
                let spoken = if offline {
                    format!("{result} Saved on this iPhone. Sync pending.")
                } else if self.android_guard.is_some() {
                    let mut spoken = result;
                    if action == "finishSleep"
                        && let Some((id, _)) = self.timer
                        && let Some(sleep) = s.event(id)
                        && let Some(end) = sleep.effective_end()
                        && end >= sleep.started_at
                    {
                        let elapsed = nap_duration((end - sleep.started_at).num_seconds());
                        spoken = format!("Sleep finished. That nap lasted {elapsed}.");
                    }
                    format!("{spoken} Saved on this phone.")
                } else {
                    result
                };
                json!({"spoken":spoken}).to_string()
            }
            "verify" if self.android_guard.is_some() => json!({"verified":true}).to_string(),
            _ if offline || s.selected_timer_gap().is_some() => {
                "Reconnect to Bubsie to refresh your logs.".into()
            }
            _ => match answer(s, action, value, false) {
                Ok(mut spoken) => {
                    if self.android_guard.is_some()
                        && action != "elapsed"
                        && s.journal
                            .selected
                            .and_then(|id| s.journal.recent.get(&id))
                            .is_some_and(|logs| logs.len() >= crate::journal::RECENT_LIMIT)
                    {
                        spoken.insert_str(0, "Based on recent logs only. ");
                    }
                    json!({"spoken":spoken}).to_string()
                }
                Err(error) => error.into(),
            },
        }
    }
}

fn nap_duration(seconds: i64) -> String {
    let elapsed = crate::assistant::duration(seconds);
    if (60..3600).contains(&seconds) && seconds % 60 != 0 {
        format!("{elapsed} and {}", crate::assistant::duration(seconds % 60))
    } else {
        elapsed
    }
}

#[test]
fn short_naps_retain_the_seconds_in_the_receipt() {
    assert_eq!(nap_duration(1), "1 second");
    assert_eq!(nap_duration(60), "1 minute");
    assert_eq!(nap_duration(171), "2 minutes and 51 seconds");
    assert_eq!(nap_duration(4380), "1 hour and 13 minutes");
}
