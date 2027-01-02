use super::{State, TimerAction};
use crate::model::{Baby, Details, Event, Feed, Id, Instant, Kind, Side, elapsed};
use chrono::TimeDelta;
use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

fn side(details: &Details) -> Option<Side> {
    match details {
        Details::Feed {
            feed: Feed::Breast { side },
            ..
        } => Some(side.unwrap_or(Side::Both)),
        Details::Pump { side, .. } => Some(*side),
        _ => None,
    }
}

pub(super) fn breastfeed(mut events: Vec<Event>) -> Details {
    events.retain(|e| {
        matches!(
            e.details,
            Details::Feed {
                feed: Feed::Breast { .. },
                ..
            }
        )
    });
    Details::inferred(Kind::Feed, &events)
}

impl State {
    // A notification or tile may survive a change of server, user or baby.
    pub(super) fn control_scope(&self, id: Id) -> Option<String> {
        let owner = self.owner.as_ref()?;
        let mut hash = DefaultHasher::new();
        (owner.user, &owner.server.web, &owner.server.api, id).hash(&mut hash);
        Some(format!("{:x}", hash.finish()))
    }

    pub(super) fn scope(&self, baby: &Baby) -> Option<String> {
        let owner = self.owner.as_ref()?;
        if !self.journal.recent.contains_key(&baby.id)
            || self.unsaved
            || owner.server.web != self.web
            || self.journal.profile.as_ref()?.me.id != owner.user
        {
            return None;
        }
        self.control_scope(baby.id)
    }

    pub(super) fn timer(&self, events: &[Event], kind: Kind) -> Option<Event> {
        events
            .iter()
            .find(|e| e.kind() == kind && e.active_timer())
            .cloned()
    }

    pub(crate) fn controls(&self) -> Value {
        let Some(profile) = &self.journal.profile else {
            return json!({"replayPending": self.replay_pending()});
        };
        let mut data = json!({"multiple":profile.my_babies.len()>1,"timers":{}});
        for baby in &profile.my_babies {
            let Some(scope) = self.scope(baby) else {
                continue;
            };
            let selected = self.journal.selected == Some(baby.id) && self.ready();
            if selected {
                data["baby"] = json!(baby.name);
                data["scope"] = json!(scope);
            }
            let events = self
                .journal
                .visible(baby.id, &self.journal.recent[&baby.id]);
            for kind in [Kind::Sleep, Kind::Feed, Kind::Pump, Kind::Diaper] {
                let key = kind.key();
                let prefix = format!("{scope}/{key}");
                if kind != Kind::Diaper
                    && let Some(e) = self.timer(&events, kind)
                {
                    let paused = !e.running();
                    let action = format!(
                        "{prefix}/{}/{}",
                        e.id,
                        if paused { "paused" } else { "live" }
                    );
                    let timer = json!({"baby":baby.name,"title":kind.label(),"start":e.started_at.timestamp_millis(),
                    "side":side(&e.details).map(Side::label),
                    "elapsed":e.ended_at.map(|end|elapsed(end-e.started_at)),
                    "finish":format!("{action}/finish"),
                    "toggle":format!("{action}/{}", if paused {"resume"} else {"pause"}),
                    "switch": (side(&e.details).is_some() && !paused).then(||format!("{action}/switch"))});
                    if selected {
                        data[key] = timer.clone();
                    }
                    data["timers"][&prefix] = timer;
                    #[cfg(any(target_os = "android", test))]
                    {
                        let notification = &mut data["timers"][&prefix];
                        // Android counts from a wall-clock time on this device.
                        notification["start"] = json!(
                            e.started_at
                                .timestamp_millis()
                                .saturating_sub(self.journal.clock_offset_ms)
                        );
                        let eligible =
                            !paused && e.started_at <= self.now && !self.journal.blocked(e.id);
                        let local = e.logged_by_id == Some(profile.me.id)
                            && self
                                .journal
                                .local_starts
                                .get(&baby.id)
                                .and_then(|by_kind| by_kind.get(&kind))
                                == Some(&e.id);
                        notification["liveUpdate"] = json!(eligible && local);
                        let can_pin = eligible && !local && e.version.is_some();
                        notification["canPin"] = json!(can_pin);
                        let prefs = &self.journal.prefs;
                        if can_pin
                            && e.logged_by_id.is_some_and(|author| author != profile.me.id)
                            && !prefs.station
                            && prefs.timer_status_bar
                        {
                            match prefs.pin_partner_timers.get(&baby.id) {
                                Some(enabled) => notification["autoPin"] = json!(enabled),
                                None => notification["pinOffer"] = json!(baby.id),
                            }
                        }
                        notification["kind"] = json!(key);
                    }
                } else if selected && kind != Kind::Pump {
                    let last = events
                        .iter()
                        .find(|e| e.kind() == kind)
                        .map(|e| e.id)
                        .unwrap_or_default();
                    data[key] = json!({"create":format!("{prefix}/{last}/create")});
                }
            }
        }
        data["replayPending"] = json!(self.replay_pending());
        data
    }

    /// The controls Android draws. `control` still accepts commands for a hidden
    /// timer, so a tap that raced with the setting is not lost.
    #[cfg(any(target_os = "android", test))]
    pub(crate) fn shown_controls(&self) -> Value {
        let prefs = &self.journal.prefs;
        let mut data = self.controls();
        if let Some(timers) = data.get_mut("timers").and_then(Value::as_object_mut) {
            timers.retain(|key, _| {
                prefs
                    .timers
                    .iter()
                    .any(|kind| key.rsplit('/').next() == Some(kind.key()))
            });
        }
        data["statusBar"] = json!(prefs.timer_status_bar);
        data["deliveryRevision"] = json!(self.delivery_revision);
        if self.delivery.is_none()
            && self.owner.is_some()
            && !prefs.station
            && !prefs.timers.is_empty()
            && prefs.push_choice != crate::model::PushChoice::Off
        {
            data["deliveryPending"] = json!(true);
        }
        if let Some(scope) = self.push_scope() {
            data["pushScope"] = json!(scope);
            if let Some(project) = self.active_fcm() {
                data["firebase"] = json!(project);
            }
        }
        data["askNotifications"] = json!(
            self.delivery.is_some()
                && !prefs.timers.is_empty()
                && self.baby().is_some()
                && !prefs.station
                && !self.needs_push_choice()
                && prefs.push_choice != crate::model::PushChoice::Off
        );
        data["lockScreenDetails"] = json!(prefs.lock_screen_details);
        data
    }

    #[cfg(any(target_os = "android", test))]
    pub(super) fn control_update(&self, receipts: &[(String, bool)]) -> Value {
        let mut data = self.shown_controls();
        data["reminders"] = self.reminder_snapshot();
        data["receipts"] = json!(receipts);
        #[cfg(any(test, all(target_os = "android", feature = "android-voice")))]
        {
            data["voice"] = super::shortcuts::bridge::android_snapshot(self);
        }
        if let Some(owner) = &self.owner {
            data["account"] = json!(format!("{} {}", owner.user, owner.server.web));
        } else if self.account_gone {
            data["account"] = Value::Null;
        }
        data
    }

    pub(super) fn push_scope(&self) -> Option<String> {
        let prefs = &self.journal.prefs;
        if !(self.ntfy_selected() || self.uses_server_push())
            || prefs.station
            || prefs.timers.is_empty()
            || self.timers_allowed != Some(true)
        {
            return None;
        }
        let profile = self.journal.profile.as_ref()?;
        let household = profile.my_household.as_ref()?.id;
        let owner = self.owner.as_ref()?;
        if owner.server.web != self.web || owner.user != profile.me.id {
            return None;
        }
        if self.os == crate::platform::Os::Ios {
            let relay = self.delivery.as_ref()?.apple? == crate::api::AppleDelivery::Relay;
            let mut hash = DefaultHasher::new();
            (
                owner.user,
                household,
                &owner.server.web,
                &owner.server.api,
                relay,
            )
                .hash(&mut hash);
            return Some(format!("{:x}", hash.finish()));
        }
        let route = self
            .active_fcm()
            .map_or_else(|| String::from("ntfy"), |p| p.route());
        Some(format!(
            "{} {} {} {} {}",
            owner.user,
            household,
            owner.server.web,
            route,
            owner.server.api.origin().ascii_serialization()
        ))
    }

    pub(super) fn register_push(&mut self, value: &str) {
        use crate::api::Request;
        let Some(owner) = self.owner.clone() else {
            return;
        };
        let registration = match value {
            "off" | "unregistered" => {
                self.push_status = if value == "off" { "" } else { "failed" };
                json!({})
            }
            "missing" => {
                self.push_status = "missing";
                return;
            }
            "failed" => {
                self.push_status = "failed";
                return;
            }
            "server" => {
                self.push_status = "server";
                return;
            }
            _ => {
                let Some(scope) = self.push_scope() else {
                    return;
                };
                let Ok(body) = serde_json::from_str::<Value>(value) else {
                    return;
                };
                if body["scope"] != scope || !body["topic"].is_string() {
                    return;
                }
                let Some(household) = self
                    .journal
                    .profile
                    .as_ref()
                    .and_then(|p| p.my_household.as_ref())
                else {
                    return;
                };
                if self.os == crate::platform::Os::Ios {
                    let Some(mode) = self.delivery.as_ref().and_then(|d| d.apple) else {
                        return;
                    };
                    let mut apple = body["apple"].clone();
                    if !apple.is_object() {
                        return;
                    }
                    apple["mode"] = json!(mode);
                    apple["kinds"] = json!(self.journal.prefs.timers);
                    json!({"household":household.id,"topic":body["topic"],"apple":apple.to_string()})
                } else if let Some(project) = self.active_fcm() {
                    if body["appId"] != project.app_id || !body["fid"].is_string() {
                        return;
                    }
                    json!({"household":household.id,"topic":body["topic"],"appId":project.route(),"fid":body["fid"]})
                } else {
                    json!({
                        "household":household.id,
                        "topic":body["topic"],
                        "publicKey":body["publicKey"],
                        "auth":body["auth"],
                    })
                }
            }
        };
        if registration["topic"].is_string() {
            self.push_status = "connecting";
        }
        self.requests
            .retain(|r| !matches!(r, Request::TimerPush(..)));
        self.enqueue(Request::TimerPush(Box::new(owner), registration));
    }

    #[cfg(any(test, target_os = "android"))]
    fn offer_partner_pinning(&mut self, segment: &str) -> bool {
        if !self.can_pin_partner_timers()
            || self.busy()
            || matches!(self.page, super::Page::Confirm(_))
        {
            return false;
        }
        // Validate the exact interval against the current account even after a cold launch.
        let Some(baby) = self.shown_controls()["timers"]
            .as_object()
            .and_then(|timers| timers.values().find(|t| t["finish"] == segment))
            .and_then(|t| t["pinOffer"].as_str())
            .and_then(|id| Id::parse_str(id).ok())
        else {
            return false;
        };
        // Closing the sheet counts as keeping pinning off.
        self.set_partner_pinning(baby, false);
        self.open(super::Page::Confirm(super::Confirm::PinPartnerTimers(baby)));
        true
    }

    pub(crate) fn control(&mut self, command: &str) -> bool {
        #[cfg(any(test, target_os = "android"))]
        if let Some(segment) = command.strip_prefix("timer-open:") {
            return self.offer_partner_pinning(segment);
        }
        #[cfg(any(test, target_os = "android"))]
        if command == "timer-wake" {
            if self.push_scope().is_none()
                && !(self.delivery.is_none()
                    && self.owner.is_some()
                    && self.timers_allowed == Some(true)
                    && !self.journal.prefs.station
                    && !self.journal.prefs.timers.is_empty()
                    && ((self.hosted_push()
                        && self.journal.prefs.push_choice
                            == crate::model::PushChoice::ServerDefault)
                        || matches!(
                            self.journal.prefs.push_choice,
                            crate::model::PushChoice::Firebase(_)
                        )))
            {
                return false;
            }
            // An in-flight read may predate this wake. Ensure at least one
            // read starts after the hint, even when a second hint races it.
            use crate::api::Request;
            if let Some(Request::Recent(id)) = self.current
                && !self
                    .requests
                    .iter()
                    .any(|r| matches!(r, Request::Recent(other) if *other == id))
            {
                self.requests.push_back(Request::Recent(id));
            }
            self.live = Default::default();
            self.wake_replay();
            return true;
        }
        if matches!(command, "replay" | "refresh") {
            self.wake_replay();
            return true;
        }
        if let Some((command, tap)) = command.split_once('?') {
            return self.tap(command, tap);
        }
        let data = self.controls();
        let command = if let Some(stop) = command.strip_prefix("selected/") {
            if data["sleep"]["finish"].as_str() != Some(stop) {
                return false;
            }
            stop
        } else {
            command
        };
        for kind in [Kind::Sleep, Kind::Feed, Kind::Pump, Kind::Diaper] {
            if data[kind.key()]["create"].as_str() == Some(command) {
                let events = self.events();
                if self.just_ended(&events, kind) {
                    return false;
                }
                let details = match kind {
                    Kind::Diaper => Details::inferred(kind, &[]),
                    Kind::Feed => breastfeed(events),
                    _ => Details::inferred(kind, &events),
                };
                return self.start_segment(Id::new_v4(), details, None);
            }
        }
        let Some(timers) = data["timers"].as_object() else {
            return false;
        };
        for timer in timers.values() {
            let Some(op) = ["finish", "toggle", "switch"]
                .into_iter()
                .find(|key| timer[*key].as_str() == Some(command))
            else {
                continue;
            };
            let Some(id) = command
                .split('/')
                .nth(2)
                .and_then(|id| Id::parse_str(id).ok())
            else {
                return false;
            };
            let Some(event) = self.entry_anywhere(id) else {
                return false;
            };
            let action = match op {
                "switch" => TimerAction::Switch,
                "toggle" if event.paused => TimerAction::Resume,
                "toggle" => TimerAction::Pause,
                _ => TimerAction::Finish,
            };
            return self.change_timer(event, action);
        }
        false
    }

    pub(super) fn entry_anywhere(&self, id: Id) -> Option<Event> {
        self.journal.recent.iter().find_map(|(baby, recent)| {
            let events = self.journal.visible(*baby, recent);
            events.into_iter().find(|e| e.id == id)
        })
    }

    pub(super) fn just_ended(&self, events: &[Event], kind: Kind) -> bool {
        events
            .iter()
            .any(|e| e.kind() == kind && self.now - e.end(self.now) < TimeDelta::seconds(3))
    }

    pub(super) fn start_segment(
        &mut self,
        id: Id,
        details: Details,
        ended: Option<Instant>,
    ) -> bool {
        self.log(Event {
            paused: false,
            version: None,
            logged_by_id: None,
            created_at: None,
            id,
            baby_id: self.journal.selected.unwrap(),
            started_at: self.now,
            ended_at: ended.or(details.instant().then_some(self.now)),
            details,
        })
    }
}
