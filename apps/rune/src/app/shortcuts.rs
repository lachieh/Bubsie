use super::{Details, Event, Id, Kind, Side, State, TimerGap};
use crate::assistant::{Data, Feed, Log, Query, Timer};

#[cfg(any(test, target_os = "ios"))]
pub(super) mod background;

const RECONNECT: &str = "Reconnect to Bubsie to check for timers.";
const DENIED: &str = "Open Bubsie to check access to this baby.";
const STALE: &str = "Check the latest logs in Bubsie and try again.";

#[derive(PartialEq)]
enum QuickCare {
    TimerActive,
    JustLogged,
    Ready { kind: Kind, latest: Option<Id> },
}

impl QuickCare {
    fn capture(s: &State, command: &str) -> Option<Self> {
        let kind = Kind::HOME.into_iter().find(|k| k.key() == command)?;
        let events = s.events();
        if kind != Kind::Diaper && s.timer(&events, kind).is_some() {
            return Some(Self::TimerActive);
        }
        if s.just_ended(&events, kind) {
            return Some(Self::JustLogged);
        }
        let latest = events.iter().find(|e| e.kind() == kind).map(|e| e.id);
        Some(Self::Ready { kind, latest })
    }

    fn run(&self, s: &mut State, offline: bool) -> String {
        match self {
            Self::TimerActive if offline || s.selected_timer_gap().is_some() => RECONNECT.into(),
            Self::TimerActive => "Finish the current timer first.".into(),
            Self::JustLogged => "Check the entry just logged in Bubsie.".into(),
            Self::Ready { kind, .. } => match kind {
                Kind::Sleep => s.run_shortcut("sleep", "", offline),
                Kind::Diaper => s.run_shortcut("diaper", "wet", offline),
                Kind::Feed => s.run_shortcut("quickCare", "feed", offline),
                _ => STALE.into(),
            },
        }
    }
}

fn breast(event: &Event) -> Option<Side> {
    match event.details {
        Details::Feed {
            feed: Feed::Breast { side },
            ..
        } => side,
        _ => None,
    }
}

fn answer(
    state: &State,
    question: &str,
    zone: &str,
    offline: bool,
) -> Result<String, &'static str> {
    let Some(profile) = &state.journal.profile else {
        return Err("Open Bubsie and select a baby.");
    };
    let Ok(zone) = zone.parse() else {
        return Err("Bubsie couldn’t read your time zone.");
    };
    let incomplete = question == "elapsed" && (offline || state.selected_timer_gap().is_some());
    let mut entries = state.events();
    if incomplete {
        entries.retain(|event| state.local_timer(event));
    }
    let log = Log {
        babies: &profile.my_babies,
        caller: profile.me.id,
        entries: &entries,
        now: state.now,
        zone,
        ounces: state.journal.prefs.ounces,
    };
    let ask = |query| log.ask(state.journal.selected, query);
    let unavailable = "Open Bubsie to refresh the selected baby’s logs.";
    let query = match question {
        "lastFeed" => Query::LastFeed,
        "lastSide" => Query::LastSide,
        "diapers" => Query::DiapersToday,
        "missed" => Query::SinceLastEntry,
        "overnight" => Query::Overnight,
        "elapsed" => {
            let mut active = Vec::new();
            for kind in [Timer::Feed, Timer::Sleep, Timer::Pump] {
                let Ok(answer) = ask(Query::Timer { kind }) else {
                    return Err(unavailable);
                };
                if matches!(answer.data, Data::Timer { .. }) {
                    active.push(answer.spoken);
                }
            }
            if incomplete {
                active.push(RECONNECT.into());
            }
            return Ok(if active.is_empty() {
                "No timers running.".into()
            } else {
                active.join(" ")
            });
        }
        _ => return Err("Unknown action."),
    };
    ask(query)
        .map(|answer| answer.spoken)
        .map_err(|_| unavailable)
}

impl State {
    fn selected_timer_gap(&self) -> Option<&TimerGap> {
        self.timer_gaps.get(&self.journal.selected?)
    }

    pub(super) fn local_timer(&self, event: &Event) -> bool {
        !self.journal.blocked(event.id)
            && self
                .journal
                .pending(event.id)
                .is_some_and(|op| matches!(op.change, crate::journal::Change::Create(_)))
    }

    fn shortcut_controls(&self) -> serde_json::Value {
        let mut controls = self.controls();
        match self.selected_timer_gap() {
            Some(TimerGap::Denied) => return serde_json::Value::Null,
            Some(TimerGap::Unconfirmed) => controls["sleep"] = serde_json::Value::Null,
            None => {}
        }
        controls
    }

    fn care_timers(&self) -> Vec<(&str, Event)> {
        let mut timers = Vec::new();
        if let Some(profile) = &self.journal.profile {
            for baby in &profile.my_babies {
                if self.timer_gaps.get(&baby.id) == Some(&TimerGap::Denied) {
                    continue;
                }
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

    fn control_timer(&mut self, action: &str, value: &str, offline: bool) -> String {
        let timer = if action == "stop" || !value.is_empty() {
            let id = value.parse::<Id>().ok();
            self.care_timers()
                .into_iter()
                .map(|(_, event)| event)
                .find(|event| Some(event.id) == id)
        } else if self.selected_timer_gap() == Some(&TimerGap::Denied) {
            None
        } else if matches!(action, "finishSleep" | "finishFeed" | "finishPump") {
            let kind = match action {
                "finishFeed" => Kind::Feed,
                "finishPump" => Kind::Pump,
                _ => Kind::Sleep,
            };
            self.timer(&self.events(), kind)
        } else {
            self.timer(&self.events(), Kind::Feed)
                .filter(Event::running)
        };
        let Some(timer) = timer else {
            return match self.selected_timer_gap() {
                Some(TimerGap::Denied) => DENIED,
                Some(TimerGap::Unconfirmed) => RECONNECT,
                None if offline => RECONNECT,
                None => "That timer isn’t running.",
            }
            .into();
        };
        if self.journal.blocked(timer.id) {
            return "Resolve this entry’s sync conflict in Bubsie.".into();
        }
        if (offline || self.timer_gaps.contains_key(&timer.baby_id)) && !self.local_timer(&timer) {
            return RECONNECT.into();
        }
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
        if self.journal.timer_conflict(timer.baby_id, timer.kind()) {
            return "Resolve this timer’s sync conflict in Bubsie.".into();
        }
        let side = match breast(&timer) {
            Some(Side::Left) => Side::Right,
            Some(Side::Right) => Side::Left,
            _ => return "Start a left or right breastfeed first.".into(),
        };
        if !self.change_timer(timer, super::TimerAction::Switch) {
            return "That timer is no longer available.".into();
        }
        format!("Switched to {}.", side.label())
    }

    pub(super) fn shortcut(&mut self, action: &str, value: &str) -> String {
        self.run_shortcut(action, value, false)
    }

    fn run_shortcut(&mut self, action: &str, value: &str, offline: bool) -> String {
        if action == "widget" {
            #[cfg(any(test, target_os = "ios"))]
            if value.split('/').nth(1) == Some("home") {
                return self.run_home_action(value, offline);
            }
            if offline && self.controls()["sleep"]["create"].as_str() == Some(value) {
                return RECONNECT.into();
            }
            let controls = self.shortcut_controls();
            for (key, argument) in [("sleep", ""), ("diaper", "wet")] {
                if controls[key]["create"].as_str() == Some(value) {
                    return self.run_shortcut(key, argument, offline);
                }
            }
            return "Open Bubsie to refresh this control.".into();
        }
        if matches!(action, "liveStop" | "liveSwitch") {
            let valid = self.care_timers().iter().any(|(_, event)| {
                self.control_scope(event.baby_id)
                    .is_some_and(|scope| value == format!("{scope}/{}", event.id))
            });
            if !valid {
                for (baby, gap) in &self.timer_gaps {
                    if self
                        .control_scope(*baby)
                        .is_some_and(|scope| value.starts_with(&format!("{scope}/")))
                    {
                        return match gap {
                            TimerGap::Unconfirmed => RECONNECT,
                            TimerGap::Denied => DENIED,
                        }
                        .into();
                    }
                }
                if offline {
                    return RECONNECT.into();
                }
                return "This timer is no longer available.".into();
            }
            let operation = if action == "liveStop" {
                "stop"
            } else {
                "switch"
            };
            return self.control_timer(operation, value.split_once('/').unwrap().1, offline);
        }
        if action == "stop" || (action == "switch" && !value.is_empty()) {
            return self.control_timer(action, value, offline);
        }
        self.selected_shortcut(action, value, offline, None)
    }

    fn selected_shortcut(
        &mut self,
        action: &str,
        value: &str,
        offline: bool,
        reject_repeats_since: Option<crate::model::Instant>,
    ) -> String {
        let Some(baby_id) = self.journal.selected.filter(|_| self.ready()) else {
            return "Open Bubsie and select a baby with recent logs.".into();
        };
        if self.selected_timer_gap() == Some(&TimerGap::Denied) {
            return DENIED.into();
        }
        let details = match action {
            "finishSleep" | "finishFeed" | "finishPump" | "switch" => {
                return self.control_timer(action, "", offline);
            }
            "quickCare" if value == "feed" => super::controls::breastfeed(self.events()),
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
            _ => return answer(self, action, value, offline).unwrap_or_else(String::from),
        };
        let kind = details.kind();
        let instant = matches!(action, "milk" | "bottle" | "diaper");
        if instant
            && let Some(since) = reject_repeats_since
            && self.events().iter().any(|event| {
                event.details == details
                    && event.logged_by_id == self.owner.as_ref().map(|owner| owner.user)
                    && event.started_at >= since
                    && event.effective_end() == Some(event.started_at)
            })
        {
            return "Check the recent entry in Bubsie before repeating this action.".into();
        }
        if !instant && (offline || self.selected_timer_gap().is_some()) {
            return RECONNECT.into();
        }
        if self.log(Event {
            paused: false,
            version: None,
            logged_by_id: None,
            created_at: None,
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
    type Callback = extern "C" fn(u64, *const c_char, *const c_char);
    static CALLBACK: OnceLock<Callback> = OnceLock::new();
    pub(super) static WAKE: OnceLock<rune::Waker> = OnceLock::new();
    #[cfg(any(test, all(target_os = "android", feature = "android-voice")))]
    pub(in crate::app) mod history;
    mod voice;

    #[derive(PartialEq)]
    enum ProfileRead {
        Pending,
        Confirmed,
        Unavailable,
        Rejected,
    }

    #[derive(PartialEq)]
    struct Binding {
        scope: String,
        household: Id,
        target: Id,
        control: Option<QuickCare>,
    }

    struct Command {
        id: u64,
        action: String,
        scope: Option<String>,
        value: String,
        queued: std::time::Instant,
        refresh_started: bool,
        selected: Option<Id>,
        binding: Option<Binding>,
        profile: ProfileRead,
        voice: Option<voice::Request>,
        #[cfg(test)]
        thread: std::thread::ThreadId,
    }
    static REQUESTS: Mutex<Vec<Command>> = Mutex::new(Vec::new());
    static REPLIES: Mutex<Vec<(Command, String)>> = Mutex::new(Vec::new());
    const EMPTY: &str = r#"{"edited":[],"kinds":[],"preserve":[],"timers":[]}"#;
    static LAST: Mutex<(u64, String)> = Mutex::new((0, String::new()));
    #[unsafe(no_mangle)]
    extern "C" fn bubsie_register(callback: Callback) {
        let _ = CALLBACK.set(callback);
    }
    #[cfg(target_os = "ios")]
    #[unsafe(no_mangle)]
    extern "C" fn bubsie_timers_allowed(allowed: bool, supports_push: bool) {
        crate::platform::APPLE_PUSH.store(supports_push, std::sync::atomic::Ordering::Relaxed);
        crate::platform::set_timers_allowed(allowed);
        if let Some(wake) = WAKE.get() {
            wake();
        }
    }
    #[cfg(target_os = "ios")]
    #[unsafe(no_mangle)]
    extern "C" fn bubsie_reminders_allowed(allowed: bool) {
        crate::platform::set_reminders_allowed(allowed);
        if let Some(wake) = WAKE.get() {
            wake();
        }
    }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn bubsie_action(id: u64, action: *const c_char, value: *const c_char) {
        unsafe { enqueue(id, action, value, None) }
    }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn bubsie_voice(
        id: u64,
        action: *const c_char,
        value: *const c_char,
        allowed: extern "C" fn(u64) -> bool,
    ) {
        unsafe { enqueue(id, action, value, Some(voice::Request::new(allowed))) }
    }

    unsafe fn enqueue(
        id: u64,
        action: *const c_char,
        value: *const c_char,
        voice: Option<voice::Request>,
    ) {
        // Swift lends both null-terminated strings for the duration of this call.
        let copy = |p| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
        push(id, copy(action), copy(value), voice);
    }

    fn push(id: u64, action: String, value: String, voice: Option<voice::Request>) {
        let (scope, action) = match action.split_once('/') {
            Some((scope, action)) => (Some(scope.to_owned()), action.to_owned()),
            None => (None, action),
        };
        REQUESTS.lock().unwrap().push(Command {
            id,
            scope,
            action,
            value,
            queued: std::time::Instant::now(),
            refresh_started: false,
            selected: None,
            binding: None,
            profile: ProfileRead::Pending,
            voice,
            #[cfg(test)]
            thread: std::thread::current().id(),
        });
        if let Some(wake) = WAKE.get() {
            wake();
        }
    }
    #[cfg(any(test, all(target_os = "android", feature = "android-voice")))]
    pub(crate) fn submit_android(
        id: u64,
        action: String,
        value: String,
        guard: String,
        allowed: extern "C" fn(u64) -> bool,
    ) {
        #[cfg(all(target_os = "android", feature = "android-voice"))]
        let _ = CALLBACK.set(crate::platform::voice_reply);
        let mut request = voice::Request::new(allowed);
        request.android_guard = Some(guard);
        push(id, action, value, Some(request));
    }

    #[unsafe(no_mangle)]
    pub(crate) extern "C" fn bubsie_cancel(id: u64) {
        REQUESTS.lock().unwrap().retain(|command| command.id != id);
        REPLIES
            .lock()
            .unwrap()
            .retain(|(command, _)| command.id != id);
    }

    fn reject_commands(send: Callback, message: &CStr) {
        let commands = std::mem::take(&mut *REQUESTS.lock().unwrap());
        let replies = std::mem::take(&mut *REPLIES.lock().unwrap());
        for command in commands
            .into_iter()
            .chain(replies.into_iter().map(|r| r.0))
            .filter(|c| c.id != 0)
        {
            send(command.id, message.as_ptr(), std::ptr::null());
        }
    }
    #[cfg(all(target_os = "ios", not(test)))]
    pub fn membership_changed(s: &State) {
        let Some(&send) = CALLBACK.get() else { return };
        reject_commands(
            send,
            c"Family profiles changed. Check Bubsie before trying again.",
        );
        let snapshot = activity_snapshot(s);
        *LAST.lock().unwrap() = (s.revision, snapshot.clone());
        publish_snapshot(send, s, &snapshot);
    }
    pub fn reject_pending() {
        if let Some(&send) = CALLBACK.get() {
            let mut last = LAST.lock().unwrap();
            if last.1 != EMPTY {
                last.1 = EMPTY.into();
                send(0, CString::new(EMPTY).unwrap().as_ptr(), std::ptr::null());
            }
            drop(last);
            reject_commands(send, c"Open Bubsie and retry startup first.");
        }
    }
    #[cfg(test)]
    static SENT: Mutex<Vec<(u64, String)>> = Mutex::new(Vec::new());

    #[cfg(test)]
    pub(in crate::app) fn test_bridge() -> std::sync::MutexGuard<'static, ()> {
        static SERIAL: Mutex<()> = Mutex::new(());
        let guard = SERIAL.lock().unwrap_or_else(|err| err.into_inner());
        extern "C" fn record(id: u64, pointer: *const c_char, _: *const c_char) {
            let text = unsafe { CStr::from_ptr(pointer) }
                .to_string_lossy()
                .into_owned();
            SENT.lock().unwrap().push((id, text));
        }
        bubsie_register(record);
        SENT.lock().unwrap().clear();
        REQUESTS.lock().unwrap().clear();
        REPLIES.lock().unwrap().clear();
        *LAST.lock().unwrap() = Default::default();
        guard
    }

    #[cfg(test)]
    pub(in crate::app) fn submit(id: u64, action: &str, value: &str) {
        let action = CString::new(action).unwrap();
        let value = CString::new(value).unwrap();
        unsafe { bubsie_action(id, action.as_ptr(), value.as_ptr()) };
    }

    #[cfg(test)]
    pub(in crate::app) fn submit_voice(
        id: u64,
        action: &str,
        value: &str,
        allowed: extern "C" fn(u64) -> bool,
    ) {
        let action = CString::new(action).unwrap();
        let value = CString::new(value).unwrap();
        unsafe { bubsie_voice(id, action.as_ptr(), value.as_ptr(), allowed) };
    }

    #[cfg(test)]
    pub(in crate::app) fn latest_commands() -> serde_json::Value {
        let sent = SENT.lock().unwrap();
        let (_, text) = sent.iter().rev().find(|(id, _)| *id == 0).unwrap();
        serde_json::from_str::<serde_json::Value>(text).unwrap()["commands"].take()
    }

    #[cfg(test)]
    pub(in crate::app) fn reply(id: u64) -> Option<String> {
        SENT.lock()
            .unwrap()
            .iter()
            .find(|r| r.0 == id)
            .map(|r| r.1.clone())
    }

    #[test]
    fn bridge_rejects_stale_commands_and_only_defers_mutation_replies() {
        let _guard = test_bridge();
        let mut state = State::default();
        let queue = |id| unsafe { bubsie_action(id, c"sleep".as_ptr(), c"".as_ptr()) };
        queue(1);
        assert!(!poll(&mut state, false));
        assert!(REQUESTS.lock().unwrap().is_empty());
        assert_eq!(SENT.lock().unwrap()[0], (0, EMPTY.into()));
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
        drop(sent);
        state.owner = Some(crate::storage::Owner {
            server: crate::storage::Server {
                web: state.web.clone(),
                api: state.web.join("/graphql").unwrap(),
            },
            user: state.journal.profile.as_ref().unwrap().me.id,
        });
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("unwritable");
        std::fs::write(&path, "not a directory").unwrap();
        let (wake, notice) = std::sync::mpsc::channel();
        state.engine = Some(crate::engine::Engine::new(
            crate::storage::Vault::isolated(path),
            std::sync::Arc::new(move || {
                let _ = wake.send(());
            }),
        ));
        state.now = chrono::Utc::now();
        state.next_refresh = state.now + chrono::TimeDelta::minutes(10);
        state.unsaved = true;
        queue(6);
        unsafe {
            bubsie_action(4, c"diapers".as_ptr(), c"America/New_York".as_ptr());
            bubsie_action(5, c"bottle".as_ptr(), c"-1".as_ptr());
        }

        assert!(!poll(&mut state, false));
        assert!(
            state
                .requests
                .iter()
                .any(|r| matches!(r, crate::api::Request::Profile))
        );
        state.requests.clear();
        profile_received();
        assert!(poll(&mut state, false));
        {
            let sent = SENT.lock().unwrap();
            assert!(
                sent.iter()
                    .any(|(id, result)| *id == 4 && result.contains("Today Olive"))
            );
            assert!(
                sent.iter()
                    .any(|(id, result)| *id == 5 && result.contains("milliliters"))
            );
            assert!(sent.iter().all(|(id, _)| *id != 6));
        }
        assert!(state.saving);
        notice
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        state.poll(0., &mut rune::Tx::default());
        assert!(state.unsaved && !state.saving);
        poll(&mut state, false);
        assert!(
            SENT.lock()
                .unwrap()
                .iter()
                .any(|(id, result)| *id == 6 && result.contains("Couldn’t save"))
        );
        state.engine = None;
        state.current = None;
        state.requests.clear();
        unsafe { bubsie_action(7, c"stop".as_ptr(), c"missing".as_ptr()) };
        assert!(!poll(&mut state, false));
        state.requests.clear();
        profile_received();
        assert!(poll(&mut state, false));
        assert!(
            SENT.lock()
                .unwrap()
                .iter()
                .any(|(id, result)| *id == 7 && result.contains("isn’t running"))
        );
        let pending = state.journal.outbox.len();
        queue(8);
        unsafe { bubsie_action(9, c"diapers".as_ptr(), c"America/New_York".as_ptr()) };
        assert!(!poll(&mut state, false));
        state.requests.clear();
        let replacement = Id::new_v4();
        state.journal.selected = Some(replacement);
        state.journal.recent.insert(replacement, vec![]);
        profile_received();
        assert!(poll(&mut state, false));
        queue(10);
        assert!(!poll(&mut state, false));
        state.requests.clear();
        assert!(poll(&mut state, false));
        assert_eq!(state.journal.outbox.len(), pending);
        for expected in [8, 9, 10] {
            assert!(
                SENT.lock()
                    .unwrap()
                    .iter()
                    .any(|(id, text)| *id == expected && text.contains("selected child"))
            );
        }
    }

    // Restoring recent logs delays control actions, but Swift still needs the
    // current identity to scope an intent arriving during that read.
    pub(in crate::app) fn verified_scope(s: &State) -> Option<String> {
        let selected = s.journal.selected?;
        let owner = s.owner.as_ref()?;
        let profile = s.journal.profile.as_ref()?;
        if s.unsaved
            || s.journal.prefs.station
            || s.page == crate::app::Page::Station
            || owner.server.web != s.web
            || owner.user != profile.me.id
            || profile.my_household.is_none()
            || !profile.household_members.iter().any(|m| m.id == owner.user)
            || !profile.my_babies.iter().any(|b| b.id == selected)
            || profile.archived_babies.iter().any(|b| b.id == selected)
            || !s.has_recent()
            || s.selected_timer_gap() == Some(&TimerGap::Denied)
            || s.waiting_for_recent.is_some_and(|(id, _)| id != selected)
        {
            return None;
        }
        s.control_scope(selected)
    }

    impl Command {
        fn execute(&self, s: &mut State) -> String {
            if s.owner.is_none() || s.recovering() {
                return "Sign in to Bubsie first.".into();
            }
            if self
                .scope
                .as_ref()
                .is_some_and(|expected| s.controls()["scope"].as_str() != Some(expected))
                || self.profile == ProfileRead::Pending
                || self.selected != s.journal.selected
                || self.selected.is_none()
            {
                return "Check the selected child in Bubsie and try again.".into();
            }
            if let Some(voice) = &self.voice {
                return voice.execute(self, s);
            }
            if self.action == "quickCare" {
                if self.profile == ProfileRead::Rejected {
                    return DENIED.into();
                }
                let Some(control) = self.binding.as_ref().and_then(|b| b.control.as_ref()) else {
                    return "Open Bubsie and check the selected baby before using this control."
                        .into();
                };
                if self.binding != self.binding(s) {
                    return STALE.into();
                }
                return control.run(s, self.profile == ProfileRead::Unavailable);
            }
            if self.profile == ProfileRead::Confirmed {
                return s.shortcut(&self.action, &self.value);
            }
            // Only an explicit outage can use the same verified cached membership.
            if self.profile != ProfileRead::Unavailable
                || self.binding.is_none()
                || self.binding != self.binding(s)
            {
                return DENIED.into();
            }
            match self.action.as_str() {
                "diaper" | "milk" | "bottle" | "widget" | "liveStop" | "liveSwitch"
                | "finishSleep" | "elapsed" => s.run_shortcut(&self.action, &self.value, true),
                "switch" if self.value.is_empty() => s.run_shortcut("switch", "", true),
                "sleep" | "pump" | "breast" => RECONNECT.into(),
                _ => "Reconnect to Bubsie to refresh your logs.".into(),
            }
        }

        fn binding(&self, s: &State) -> Option<Binding> {
            let profile = s.journal.profile.as_ref()?;
            let scope = verified_scope(s)?;
            let target = match self.action.as_str() {
                "liveStop" | "liveSwitch" => {
                    let (expected, _) = self.value.split_once('/')?;
                    profile
                        .my_babies
                        .iter()
                        .find(|baby| s.control_scope(baby.id).as_deref() == Some(expected))?
                        .id
                }
                "widget" if self.value.split_once('/')?.0 == scope => s.journal.selected?,
                _ if self.scope.as_ref() == Some(&scope) => s.journal.selected?,
                _ => return None,
            };
            if profile.archived_babies.iter().any(|b| b.id == target) {
                return None;
            }
            let control = if self.action == "quickCare" {
                Some(QuickCare::capture(s, &self.value)?)
            } else {
                None
            };
            Some(Binding {
                scope,
                household: profile.my_household.as_ref()?.id,
                target,
                control,
            })
        }
    }

    fn update_reads(mut update: impl FnMut(&mut Command)) {
        for command in REQUESTS.lock().unwrap().iter_mut() {
            #[cfg(test)]
            if command.thread != std::thread::current().id() {
                continue;
            }
            if command.refresh_started && command.profile != ProfileRead::Rejected {
                update(command);
            }
        }
    }

    pub(in crate::app) fn profile_received() {
        update_reads(|command| command.profile = ProfileRead::Confirmed);
    }

    pub(in crate::app) fn read_failed(request: &crate::api::Request, error: &crate::api::Error) {
        use crate::api::Request;
        match request {
            Request::Profile => update_reads(|command| {
                command.profile = if error.is_outage() {
                    ProfileRead::Unavailable
                } else {
                    ProfileRead::Rejected
                };
            }),
            Request::Recent(id) => update_reads(|command| {
                if command.selected == Some(*id)
                    || command.binding.as_ref().is_some_and(|b| b.target == *id)
                {
                    if !error.is_outage() {
                        command.profile = ProfileRead::Rejected;
                    } else if let Some(voice) = &mut command.voice {
                        voice.recent_unavailable = true;
                    }
                }
            }),
            _ => {}
        }
    }

    fn timer_reads_pending(s: &State) -> bool {
        use crate::api::Request;
        s.current
            .iter()
            .chain(&s.requests)
            .any(|request| matches!(request, Request::Recent(_) | Request::Profile))
    }

    fn take_ready(s: &mut State) -> Vec<Command> {
        let mut requests = REQUESTS.lock().unwrap();
        requests
            .extract_if(.., |command| {
                if command.id == 0 {
                    return true;
                }
                // An intent can reach the app before the focus notification starts a refresh.
                if !command.refresh_started && s.owner.is_some() {
                    command.selected = s.journal.selected;
                    command.binding = command.binding(s);
                    if let Some(voice) = &mut command.voice {
                        voice.bind(s, &command.action);
                    }
                    command.refresh_started = true;
                    s.refresh();
                }
                let ready = !timer_reads_pending(s);
                #[cfg(any(test, all(target_os = "android", feature = "android-voice")))]
                if ready && command.action == "lookup" {
                    return !history::waiting(command, s);
                }
                ready
            })
            .collect()
    }

    #[cfg(any(test, all(target_os = "android", feature = "android-voice")))]
    pub(in crate::app) fn recent_received(id: Id) {
        update_reads(|command| {
            if command.selected == Some(id)
                && let Some(voice) = &mut command.voice
            {
                voice.recent_confirmed = true;
            }
        });
    }

    #[cfg(any(test, all(target_os = "android", feature = "android-voice")))]
    pub(in crate::app) use voice::android_snapshot;

    // The API address belongs to the app's token handoff, never to widget data.
    #[cfg(any(test, target_os = "ios"))]
    fn publish_snapshot(send: Callback, s: &State, snapshot: &str) {
        let endpoint = s
            .owner
            .as_ref()
            .filter(|_| s.push_scope().is_some())
            .map(|owner| CString::new(owner.server.api.as_str()).unwrap());
        send(
            0,
            CString::new(snapshot).unwrap().as_ptr(),
            endpoint
                .as_ref()
                .map_or(std::ptr::null(), |api| api.as_ptr()),
        );
    }

    #[cfg(any(test, target_os = "ios"))]
    pub(in crate::app) fn activity_snapshot(s: &State) -> String {
        let mut timers = vec![];
        let mut preserve = vec![];
        if s.owner.is_some() {
            let scope = |id: Id| s.control_scope(id).unwrap();
            if let Some(profile) = &s.journal.profile {
                preserve.extend(
                    profile
                        .my_babies
                        .iter()
                        .filter(|b| s.timer_gaps.get(&b.id) == Some(&TimerGap::Unconfirmed))
                        .map(|b| scope(b.id)),
                );
            }
            for (baby, e) in s
                .care_timers()
                .into_iter()
                .filter(|(_, e)| s.journal.prefs.timers.contains(&e.kind()))
            {
                let side = match e.details {
                    Details::Pump { side, .. } => Some(side),
                    _ => breast(&e),
                };
                timers.push(json!({
                    "id": e.id, "scope": scope(e.baby_id), "baby": baby,
                    "kind": e.kind().label(), "side": side.map(Side::label),
                    "start": e.started_at.timestamp()
                }));
            }
        }
        // An explicit local edit or deletion overrides an incomplete server read.
        let edited: Vec<_> = s
            .journal
            .outbox
            .iter()
            .filter(|op| {
                s.timer_gaps.get(&op.change.event().baby_id) == Some(&TimerGap::Unconfirmed)
            })
            .map(|op| op.change.event().id)
            .collect();
        let controls = s.shortcut_controls();
        let scope = if s.waiting_for_recent.is_some() {
            verified_scope(s)
        } else {
            controls["scope"].as_str().map(str::to_owned)
        };
        let kinds: Vec<_> = s.journal.prefs.timers.iter().map(|k| k.label()).collect();
        json!({"timers":timers, "preserve":preserve, "edited":edited, "kinds":kinds,
               "pushScope":s.push_scope(),
               "pushRevision":s.delivery_revision,
               "pendingDelivery":s.owner.is_some() && !s.journal.prefs.station
                && s.journal.prefs.push_choice != crate::model::PushChoice::Off
                && !s.journal.prefs.timers.is_empty()
                && (s.delivery.is_none() || s.timers_allowed.is_none()),
               "reading":timer_reads_pending(s) || !s.home_profile_verified,
               "home":s.ios_home(),
               "reminders":s.reminder_snapshot(),
               "replayPending":s.replay_pending(),
               "commands":{"scope":scope, "sleep":controls["sleep"]["create"], "diaper":controls["diaper"]["create"]}}).to_string()
    }

    pub fn poll(s: &mut State, _changed: bool) -> bool {
        let Some(send) = CALLBACK.get() else {
            return false;
        };
        if s.recovering() || (s.page == crate::app::Page::Loading && s.can_retry_startup()) {
            reject_pending();
            return false;
        }
        if s.page == crate::app::Page::Loading {
            return false;
        }
        let requests = take_ready(s);
        let handled = !requests.is_empty();
        #[cfg(any(test, target_os = "ios"))]
        let replay = requests.iter().any(|request| request.id == 0);
        for command in requests {
            let Command {
                id,
                ref action,
                queued,
                ..
            } = command;
            if id == 0 {
                #[cfg(any(test, target_os = "ios"))]
                if action == "timer-push" {
                    s.register_push(&command.value);
                }
                if action == "replay" {
                    s.wake_replay();
                }
                continue;
            }
            if queued.elapsed() >= std::time::Duration::from_secs(10) {
                send(
                    id,
                    c"Bubsie took too long to open. Try again.".as_ptr(),
                    std::ptr::null(),
                );
                continue;
            }
            let revision = s.revision;
            let result = command.execute(s);
            if s.revision == revision {
                if action == "quickCare" && s.toast.as_ref().is_none_or(|t| t.undo.is_none()) {
                    s.toast(&result, None);
                }
                send(id, CString::new(result).unwrap().as_ptr(), std::ptr::null());
            } else {
                REPLIES.lock().unwrap().push((command, result));
            }
        }
        if !s.saving {
            for (command, result) in std::mem::take(&mut *REPLIES.lock().unwrap()) {
                let message = CString::new(if s.unsaved {
                    "Couldn’t save. Check Bubsie.".into()
                } else if command.voice.is_some() && command.binding != command.binding(s) {
                    "The selection changed. Check Bubsie before trying again.".into()
                } else {
                    result
                })
                .unwrap();
                send(command.id, message.as_ptr(), std::ptr::null());
            }
        }
        #[cfg(any(test, target_os = "ios"))]
        let mut last = LAST.lock().unwrap();
        #[cfg(any(test, target_os = "ios"))]
        if !s.saving && (_changed || handled || last.0 != s.revision || last.1.is_empty()) {
            let snapshot = activity_snapshot(s);
            last.0 = s.revision;
            if replay || last.1 != snapshot {
                last.1 = snapshot;
                publish_snapshot(*send, s, &last.1);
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
        assert_eq!(
            feed.logged_by_id,
            Some(s.journal.profile.as_ref().unwrap().me.id)
        );
        assert_eq!(feed.created_at, Some(s.now));
        s.shortcut("stop", &feed.id.to_string());
        assert_eq!(s.journal.selected, Some(second));
        assert_eq!(s.care_timers().len(), 1);
        let sleep = s.events()[0].id.to_string();
        s.journal.profile.as_mut().unwrap().my_babies.pop();
        let pending = s.journal.outbox.len();
        assert!(s.shortcut("stop", &sleep).contains("isn’t running"));
        assert!(s.care_timers().is_empty());
        assert!(s.events().is_empty());
        assert_eq!(s.journal.outbox.len(), pending);
        assert!(
            s.journal
                .pending(sleep.parse().unwrap())
                .unwrap()
                .change
                .event()
                .running()
        );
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
        assert!(
            s.shortcut("lastSide", "America/New_York")
                .contains("the right")
        );
    }
    #[test]
    fn questions_use_visible_entries_and_the_callers_last_entry() {
        let mut s = State::default();
        crate::scenes::today(&mut s);
        let zone = "America/New_York";
        s.shortcut("bottle", "90");
        assert!(s.shortcut("lastFeed", zone).contains("90 ml"));
        s.shortcut("diaper", "wet");
        assert!(s.shortcut("diapers", zone).contains("Today Olive had"));
        assert!(s.shortcut("missed", zone).contains("Since your last entry"));
        assert!(s.shortcut("diapers", "invalid").contains("time zone"));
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
        assert!(
            s.shortcut("elapsed", "America/New_York")
                .contains("pump timer")
        );
        assert!(
            !s.shortcut("elapsed", "America/New_York")
                .contains("sleep timer")
        );
    }
}
