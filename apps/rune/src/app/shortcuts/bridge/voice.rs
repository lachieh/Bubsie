use super::{Command, DENIED, Id, Kind, ProfileRead, State, answer, json};

pub(super) struct Request {
    allowed: extern "C" fn(u64) -> bool,
    timer: Option<(Id, bool)>,
    pub(super) recent_unavailable: bool,
}

fn target(s: &State, action: &str) -> Option<(Id, bool)> {
    let kind = match action {
        "sleep" | "finishSleep" => Kind::Sleep,
        "breast" | "switch" => Kind::Feed,
        "pump" => Kind::Pump,
        _ => return None,
    };
    s.events()
        .iter()
        .find(|event| event.kind() == kind && event.active_timer())
        .map(|event| (event.id, event.paused))
}

impl Request {
    pub(super) fn new(allowed: extern "C" fn(u64) -> bool) -> Self {
        Self {
            allowed,
            timer: None,
            recent_unavailable: false,
        }
    }

    pub(super) fn bind(&mut self, s: &State, action: &str) {
        self.timer = target(s, action);
    }

    pub(super) fn execute(&self, command: &Command, s: &mut State) -> String {
        if !(self.allowed)(command.id) {
            return "Unlock your iPhone and check Bubsie before trying again.".into();
        }
        if s.busy()
            || command.profile == ProfileRead::Rejected
            || command.binding.is_none()
            || command.binding != command.binding(s)
        {
            return DENIED.into();
        }
        let offline = self.recent_unavailable || command.profile != ProfileRead::Confirmed;
        let action = command.action.as_str();
        let value = &command.value;
        // Only successful answers and journal commits carry a spoken result.
        // Bridge errors remain failures, including a failed deferred save.
        match action {
            "diaper" | "milk" | "bottle" | "sleep" | "pump" | "breast" | "finishSleep"
            | "switch" => {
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
                } else {
                    result
                };
                json!({"spoken":spoken}).to_string()
            }
            _ if offline || s.selected_timer_gap().is_some() => {
                "Reconnect to Bubsie to refresh your logs.".into()
            }
            _ => match answer(s, action, value, false) {
                Ok(spoken) => json!({"spoken":spoken}).to_string(),
                Err(error) => error.into(),
            },
        }
    }
}
