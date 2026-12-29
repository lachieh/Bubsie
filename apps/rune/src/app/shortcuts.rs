use super::{Details, Event, Id, Kind, Side, State, local_day};
use crate::model::{Feed, duration};
use chrono::TimeDelta;

fn breast(event: &Event) -> Option<Side> {
    match event.details {
        Details::Feed {
            feed: Feed::Breast { side },
            ..
        } => side,
        _ => None,
    }
}

fn answer(state: &State, events: &[Event], question: &str) -> String {
    let elapsed = |e: &Event| duration((state.now - e.started_at).max(TimeDelta::zero()));
    match question {
        "lastFeed" => events.iter().find(|e| e.kind() == Kind::Feed).map_or_else(
            || "No recent feed recorded.".into(),
            |e| format!("The last feed started {} ago.", elapsed(e)),
        ),
        "lastSide" => events.iter().find_map(breast).map_or_else(
            || "No recent side recorded.".into(),
            |s| format!("Last breastfeed: {}.", s.label()),
        ),
        "elapsed" => {
            let timers: Vec<_> = events
                .iter()
                .filter(|e| e.running())
                .map(|e| format!("{}: {}", e.kind().label(), elapsed(e)))
                .collect();
            if timers.is_empty() {
                "No timers running.".into()
            } else {
                timers.join(". ")
            }
        }
        "diapers" => format!(
            "Diapers today: {}.",
            events
                .iter()
                .filter(|e| e.kind() == Kind::Diaper && local_day(e.started_at) == state.today())
                .count()
        ),
        "missed" => {
            let recent: Vec<_> = events
                .iter()
                .filter(|e| e.started_at >= state.now - TimeDelta::hours(4))
                .collect();
            let counts = Kind::ALL
                .iter()
                .map(|k| {
                    format!(
                        "{}: {}",
                        k.label(),
                        recent.iter().filter(|e| e.kind() == *k).count()
                    )
                })
                .collect::<Vec<_>>();
            format!("In the past four hours. {}.", counts.join(". "))
        }
        _ => "Unknown action.".into(),
    }
}

impl State {
    fn care_timers(&self) -> Vec<(&str, Event)> {
        let mut timers = Vec::new();
        if let Some(profile) = &self.journal.profile {
            for baby in &profile.my_babies {
                let snapshot = self
                    .journal
                    .recent
                    .get(&baby.id)
                    .map_or(&[][..], Vec::as_slice);
                for event in self
                    .journal
                    .visible(baby.id, snapshot)
                    .into_iter()
                    .filter(Event::running)
                {
                    timers.push((baby.name.as_str(), event));
                }
            }
        }
        timers
    }

    fn control_timer(&mut self, action: &str, value: &str) -> String {
        let id = value.parse::<Id>().ok();
        let timer = self
            .care_timers()
            .into_iter()
            .map(|(_, event)| event)
            .find(|event| {
                if action == "stop" || !value.is_empty() {
                    Some(event.id) == id
                } else {
                    Some(event.baby_id) == self.journal.selected
                        && event.kind()
                            == if action == "finishSleep" {
                                Kind::Sleep
                            } else {
                                Kind::Feed
                            }
                }
            });
        let Some(timer) = timer else {
            return "That timer isn’t running.".into();
        };
        if action != "switch" {
            let kind = timer.kind();
            if Some(timer.baby_id) == self.journal.selected {
                self.stop(timer.id);
            } else {
                self.queue_stop(timer);
                self.persist();
            }
            return format!("{} finished.", kind.label());
        }
        let side = match breast(&timer) {
            Some(Side::Left) => Side::Right,
            Some(Side::Right) => Side::Left,
            _ => return "Start a left or right breastfeed first.".into(),
        };
        let baby_id = timer.baby_id;
        self.queue_stop(timer);
        self.journal.queue(
            crate::journal::Change::Create(Event {
                id: Id::new_v4(),
                baby_id,
                started_at: self.now,
                ended_at: None,
                details: Details::Feed {
                    feed: Feed::Breast { side: Some(side) },
                    notes: None,
                },
            }),
            self.now,
        );
        self.persist();
        format!("Switched to {}.", side.label())
    }

    fn shortcut(&mut self, action: &str, value: &str) -> String {
        if action == "stop" || (action == "switch" && !value.is_empty()) {
            return self.control_timer(action, value);
        }
        let Some(baby_id) = self.journal.selected.filter(|_| self.ready()) else {
            return "Open Bubsie and select a baby with recent logs.".into();
        };
        let details = match action {
            "finishSleep" | "switch" => return self.control_timer(action, ""),
            "sleep" => Details::Sleep {
                location: None,
                quality: None,
                notes: None,
            },
            "diaper" if matches!(value, "wet" | "soiled" | "both") => Details::Diaper {
                wet: value != "soiled",
                soiled: value != "wet",
                color: None,
                notes: None,
            },
            "bottle" | "milk" => {
                let Ok(ml @ 1..=2000) = value.parse::<i32>() else {
                    return "Use 1 to 2000 milliliters.".into();
                };
                if action == "bottle" {
                    Details::Feed {
                        feed: Feed::Bottle {
                            amount_ml: Some(ml),
                        },
                        notes: None,
                    }
                } else {
                    Details::Pump {
                        side: Side::Both,
                        amount_ml: Some(ml),
                        notes: None,
                    }
                }
            }
            "pump" => Details::Pump {
                side: Side::Both,
                amount_ml: None,
                notes: None,
            },
            "breast" => {
                let side = match value {
                    "left" => Side::Left,
                    "right" => Side::Right,
                    _ => return "Choose left or right.".into(),
                };
                Details::Feed {
                    feed: Feed::Breast { side: Some(side) },
                    notes: None,
                }
            }
            _ => return answer(self, &self.events(), action),
        };
        let kind = details.kind();
        let instant = matches!(action, "milk" | "bottle" | "diaper");
        if self.log(Event {
            id: Id::new_v4(),
            baby_id,
            started_at: self.now,
            ended_at: instant.then_some(self.now),
            details,
        }) {
            format!(
                "{} {}.",
                kind.label(),
                if instant { "logged" } else { "started" }
            )
        } else {
            "Finish the current timer first.".into()
        }
    }
}

#[allow(unsafe_code)]
pub(super) mod bridge {
    use super::*;
    use serde_json::json;
    use std::{
        ffi::{CStr, CString, c_char},
        sync::{Mutex, OnceLock},
    };
    type Callback = extern "C" fn(u64, *const c_char);
    static CALLBACK: OnceLock<Callback> = OnceLock::new();
    static WAKE: OnceLock<rune::Waker> = OnceLock::new();
    struct Command {
        id: u64,
        action: String,
        value: String,
        queued: std::time::Instant,
    }
    static REQUESTS: Mutex<Vec<Command>> = Mutex::new(Vec::new());
    static REPLIES: Mutex<Vec<(u64, String)>> = Mutex::new(Vec::new());
    static LAST: Mutex<(u64, String)> = Mutex::new((0, String::new()));
    #[unsafe(no_mangle)]
    extern "C" fn bubsie_register(callback: Callback) {
        let _ = CALLBACK.set(callback);
    }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn bubsie_action(id: u64, action: *const c_char, value: *const c_char) {
        // Swift lends both null-terminated strings for the duration of this call.
        let copy = |p| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
        REQUESTS.lock().unwrap().push(Command {
            id,
            action: copy(action),
            value: copy(value),
            queued: std::time::Instant::now(),
        });
        if let Some(wake) = WAKE.get() {
            wake();
        }
    }
    #[unsafe(no_mangle)]
    extern "C" fn bubsie_cancel(id: u64) {
        REQUESTS.lock().unwrap().retain(|command| command.id != id);
    }
    #[cfg(target_os = "ios")]
    pub fn attach(wake: rune::Waker) {
        let _ = WAKE.set(wake);
    }
    pub fn reject_pending() {
        if let Some(send) = CALLBACK.get() {
            let mut last = LAST.lock().unwrap();
            if last.1 != "[]" {
                last.1 = "[]".into();
                send(0, c"[]".as_ptr());
            }
            drop(last);
            let pending = std::mem::take(&mut *REQUESTS.lock().unwrap());
            for command in pending {
                send(command.id, c"Open Bubsie and retry startup first.".as_ptr());
            }
        }
    }
    #[test]
    fn failed_startup_and_cancellation_discard_commands() {
        static SENT: Mutex<Vec<(u64, String)>> = Mutex::new(Vec::new());
        extern "C" fn record(id: u64, pointer: *const c_char) {
            let text = unsafe { CStr::from_ptr(pointer) }
                .to_string_lossy()
                .into_owned();
            SENT.lock().unwrap().push((id, text));
        }
        bubsie_register(record);
        let mut state = State::default();
        let queue = |id| unsafe { bubsie_action(id, c"sleep".as_ptr(), c"".as_ptr()) };
        queue(1);
        assert!(!poll(&mut state, false));
        assert!(REQUESTS.lock().unwrap().is_empty());
        assert_eq!(SENT.lock().unwrap()[0], (0, "[]".into()));
        assert_eq!(SENT.lock().unwrap()[1].0, 1);
        queue(2);
        bubsie_cancel(2);
        crate::scenes::today(&mut state);
        assert!(!poll(&mut state, true));
        queue(3);
        REQUESTS.lock().unwrap()[0].queued -= std::time::Duration::from_secs(11);
        poll(&mut state, false);
        let sent = SENT.lock().unwrap();
        assert!(sent.last().unwrap().1.contains("too long"));
        assert!(sent.iter().all(|(id, _)| *id != 2));
    }

    pub fn poll(s: &mut State, changed: bool) -> bool {
        let Some(send) = CALLBACK.get() else {
            return false;
        };
        if s.recovering() || (s.page == crate::app::Page::Loading && s.can_retry_startup()) {
            reject_pending();
            return false;
        }
        if s.page == crate::app::Page::Loading || s.waiting_for_recent.is_some() {
            return false;
        }
        let requests = std::mem::take(&mut *REQUESTS.lock().unwrap());
        let handled = !requests.is_empty();
        for Command {
            id,
            action,
            value,
            queued,
        } in requests
        {
            if queued.elapsed() >= std::time::Duration::from_secs(10) {
                send(id, c"Bubsie took too long to open. Try again.".as_ptr());
                continue;
            }
            let result = if s.owner.is_some() && !s.recovering() {
                s.shortcut(&action, &value)
            } else {
                "Sign in to Bubsie first.".into()
            };
            REPLIES.lock().unwrap().push((id, result));
        }
        if !s.saving {
            for (id, result) in REPLIES.lock().unwrap().drain(..) {
                let message = CString::new(if s.unsaved {
                    "Couldn’t save. Check Bubsie.".into()
                } else {
                    result
                })
                .unwrap();
                send(id, message.as_ptr());
            }
        }
        let mut last = LAST.lock().unwrap();
        if changed || handled || last.0 != s.revision || last.1.is_empty() {
            let mut timers = vec![];
            if s.owner.is_some() {
                for (baby, e) in s.care_timers() {
                    let side = match e.details {
                        Details::Pump { side, .. } => Some(side),
                        _ => breast(&e),
                    };
                    timers.push(json!({"id":e.id,"baby":baby,"kind":e.kind().label(),"side":side.map(Side::label),"start":e.started_at.timestamp()}));
                }
            }
            let snapshot = json!(timers).to_string();
            last.0 = s.revision;
            if last.1 != snapshot {
                last.1 = snapshot;
                send(0, CString::new(last.1.as_str()).unwrap().as_ptr());
            }
        }
        handled
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn activity_buttons_follow_the_event_across_baby_selection() {
        let mut s = State::default();
        crate::scenes::today(&mut s);
        s.shortcut("breast", "left");
        let first = s.events()[0].id.to_string();
        let profile = s.journal.profile.as_mut().unwrap();
        let mut other = profile.my_babies[0].clone();
        let second = Id::new_v4();
        other.id = second;
        profile.my_babies.push(other);
        s.journal.selected = Some(second);
        s.journal.recent.insert(second, vec![]);
        s.shortcut("sleep", "");
        assert_eq!(s.care_timers().len(), 2);
        s.shortcut("switch", &first);
        s.shortcut("stop", &first);
        let feed = s
            .care_timers()
            .into_iter()
            .find(|(_, e)| e.kind() == Kind::Feed)
            .unwrap()
            .1;
        assert_eq!(breast(&feed), Some(Side::Right));
        s.shortcut("stop", &feed.id.to_string());
        assert_eq!(s.journal.selected, Some(second));
        assert_eq!(s.care_timers().len(), 1);
        let sleep = s.events()[0].id.to_string();
        s.journal.profile.as_mut().unwrap().my_babies.pop();
        s.shortcut("stop", &sleep);
        assert!(s.care_timers().is_empty());
        assert!(s.events()[0].running());
    }

    #[test]
    fn timer_controls_are_bound_to_the_original_event() {
        let mut s = State::default();
        crate::scenes::today(&mut s);
        s.shortcut("breast", "left");
        let id = s.events()[0].id.to_string();
        assert!(s.shortcut("breast", "right").contains("first"));
        s.shortcut("switch", &id);
        assert_eq!(breast(&s.events()[0]), Some(Side::Right));
        s.shortcut("stop", &id);
        assert!(s.events()[0].running());
        assert_eq!(s.events().iter().filter(|e| e.running()).count(), 1);
        assert!(s.shortcut("lastSide", "").contains("Right"));
    }
    #[test]
    fn direct_logs_are_finished_and_validate_amounts() {
        let mut s = State::default();
        crate::scenes::today(&mut s);
        let n = s.events().len();
        s.shortcut("milk", "-1");
        s.shortcut("bottle", "90");
        s.shortcut("diaper", "wet");
        s.shortcut("milk", "60");
        assert_eq!(s.events().len(), n + 3);
        assert!(s.events().iter().all(|e| !e.running()));
        s.shortcut("sleep", "");
        s.shortcut("pump", "");
        s.shortcut("finishSleep", "");
        assert!(s.shortcut("elapsed", "").contains("Pump"));
        assert!(!s.shortcut("elapsed", "").contains("Sleep"));
    }
}
