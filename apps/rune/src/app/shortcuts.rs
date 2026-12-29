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
    fn shortcut(&mut self, action: &str, value: &str) -> String {
        let Some(baby_id) = self.journal.selected.filter(|_| self.ready()) else {
            return "Open Bubsie and select a baby with recent logs.".into();
        };
        let events = self.events();
        let running = |kind| events.iter().find(|e| e.running() && e.kind() == kind);
        let mut finish = None;
        let details = match action {
            "stop" | "finishSleep" => {
                let timer = if action == "finishSleep" {
                    running(Kind::Sleep)
                } else {
                    events
                        .iter()
                        .find(|e| e.running() && Some(e.id) == value.parse().ok())
                };
                let Some(timer) = timer else {
                    return "That timer isn’t running.".into();
                };
                self.stop(timer.id);
                return format!("{} finished.", timer.kind().label());
            }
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
            "breast" | "switch" => {
                let side = if action == "switch" {
                    let Some(timer) = running(Kind::Feed)
                        .filter(|e| value.is_empty() || Some(e.id) == value.parse().ok())
                    else {
                        return "That feed isn’t running.".into();
                    };
                    finish = Some(timer.id);
                    match breast(timer) {
                        Some(Side::Left) => Side::Right,
                        Some(Side::Right) => Side::Left,
                        _ => return "Start a left or right breastfeed first.".into(),
                    }
                } else {
                    match value {
                        "left" => Side::Left,
                        "right" => Side::Right,
                        _ => return "Choose left or right.".into(),
                    }
                };
                Details::Feed {
                    feed: Feed::Breast { side: Some(side) },
                    notes: None,
                }
            }
            _ => return answer(self, &events, action),
        };
        let kind = details.kind();
        let instant = matches!(action, "milk" | "bottle" | "diaper");
        if let Some(id) = finish {
            self.stop(id);
        }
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

#[cfg(target_os = "ios")]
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
    static REQUESTS: Mutex<Vec<(u64, String, String)>> = Mutex::new(Vec::new());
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
        REQUESTS
            .lock()
            .unwrap()
            .push((id, copy(action), copy(value)));
        if let Some(wake) = WAKE.get() {
            wake();
        }
    }
    pub fn attach(wake: rune::Waker) {
        let _ = WAKE.set(wake);
    }
    pub fn poll(s: &mut State, changed: bool) -> bool {
        let Some(send) = CALLBACK.get() else {
            return false;
        };
        if s.page == crate::app::Page::Loading || s.waiting_for_recent.is_some() {
            return false;
        }
        let requests = std::mem::take(&mut *REQUESTS.lock().unwrap());
        let handled = !requests.is_empty();
        for (id, action, value) in requests {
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
            if s.owner.is_some()
                && !s.recovering()
                && let Some(baby) = s.baby()
            {
                for e in s.events().iter().filter(|e| e.running()) {
                    let side = match e.details {
                        Details::Pump { side, .. } => Some(side),
                        _ => breast(e),
                    };
                    timers.push(json!({"id":e.id,"baby":baby.name,"kind":e.kind().label(),"side":side.map(Side::label),"start":e.started_at.timestamp()}));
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
