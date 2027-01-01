use super::*;
use crate::{
    app::{Page, TimerAction},
    model::{Kind, Profile},
    scenes,
    storage::{Owner, Server},
};

fn family() -> (State, Profile, Event) {
    let mut s = State::default();
    scenes::today(&mut s);
    let profile = s.journal.profile.clone().unwrap();
    s.owner = Some(Owner {
        user: profile.me.id,
        server: Server {
            web: s.web.clone(),
            api: s.web.join("/graphql").unwrap(),
        },
    });
    s.journal.recent.values_mut().for_each(Vec::clear);
    s.quick(Kind::Sleep);
    let mut remote = s.journal.outbox.remove(0).change.event().clone();
    remote.version = Some(1);
    remote.logged_by_id = Some(Id::new_v4());
    (s, profile, remote)
}

fn reading(s: &mut State) -> Id {
    let ticket = Id::new_v4();
    s.live.ticket = Some(ticket);
    s.live.reading = true;
    ticket
}

fn deliver(s: &mut State, ticket: Id, profile: Profile, rows: Vec<Event>) -> bool {
    let baby = s.journal.selected.unwrap();
    s.observed(
        ticket,
        Ok(Observation::Snapshot(profile, vec![(baby, rows)])),
        &mut Tx::default(),
    )
}

#[test]
fn reconnect_and_changes_of_account_or_server_reject_late_reads() {
    for case in 0..4 {
        let (mut s, profile, row) = family();
        let ticket = reading(&mut s);
        match case {
            0 => {
                s.network_changed(false);
                assert!(!s.can_observe());
                s.network_changed(true);
                assert!(s.can_observe() && s.live.cursor.is_none());
            }
            1 => s.submit(Request::SignOut),
            2 => s.web = "https://different.example.test".parse().unwrap(),
            _ => s.owner.as_mut().unwrap().user = Id::new_v4(),
        }
        assert!(!deliver(&mut s, ticket, profile, vec![row]));
        assert!(s.events().is_empty());
    }
}

#[test]
fn revisions_coalesce_and_failures_back_off_without_changing_regular_refresh() {
    let (mut s, _, _) = family();
    let refresh = s.next_refresh;
    let revision = Some(Id::new_v4());
    let mut tx = Tx::default();
    for (cursor, read) in [(revision, true), (revision, false), (None, true)] {
        let ticket = Id::new_v4();
        s.live.ticket = Some(ticket);
        s.observed(ticket, Ok(Observation::Revision(cursor)), &mut tx);
        assert_eq!(s.live.reading, read);
    }
    for (error, delay) in [
        (Error::Unavailable, 1),
        (Error::Unavailable, 2),
        (Error::ServerOutdated, 300),
    ] {
        let ticket = reading(&mut s);
        s.observed(ticket, Err(error), &mut tx);
        assert_eq!(s.live.retry_at, Some(s.now + TimeDelta::seconds(delay)));
        assert!(s.live.cursor.is_none());
    }
    assert_eq!(s.next_refresh, refresh);
    assert!(s.requests.is_empty());
}

#[test]
fn a_busy_writer_cannot_delay_a_shared_timer_or_repopulate_a_removed_child() {
    let (mut s, mut profile, remote) = family();
    s.quick(Kind::Diaper);
    let pending = s.journal.outbox[0].clone();
    s.current = Some(Request::Write(Box::new(pending.clone()), s.now));
    let ticket = reading(&mut s);
    assert!(deliver(
        &mut s,
        ticket,
        profile.clone(),
        vec![remote.clone()]
    ));
    assert!(s.event(remote.id).unwrap().running());
    assert_eq!(s.events().len(), 2);
    assert_eq!(s.journal.ready(s.now).unwrap().id, pending.id);

    profile.my_household = None;
    profile.my_babies.clear();
    let ticket = reading(&mut s);
    assert!(deliver(&mut s, ticket, profile, vec![remote]));
    assert_eq!(s.page, Page::Family);
    assert!(s.journal.selected.is_none() && s.journal.recent.is_empty());
    assert!(!s.can_observe() && s.journal.ready(s.now).is_none());
    let request = s.current.take().unwrap();
    s.respond(
        request,
        Reply::Written(Some(pending.change.event().clone())),
        &mut Tx::default(),
    );
    assert!(s.events().is_empty() && s.journal.recent.is_empty());
}

#[test]
fn overlapping_reads_keep_receipts_and_reject_stale_pauses() {
    let (mut s, profile, mut remote) = family();
    s.quick(Kind::Diaper);
    let pending = s.journal.outbox[0].clone();
    let ticket = reading(&mut s);
    let mut local = pending.change.event().clone();
    local.version = Some(1);
    s.respond(
        Request::Write(Box::new(pending), s.now),
        Reply::Written(Some(local.clone())),
        &mut Tx::default(),
    );
    s.current = Some(Request::Recent(remote.baby_id));
    deliver(&mut s, ticket, profile.clone(), vec![remote.clone()]);
    assert!(s.read_superseded);
    assert_eq!(s.events().len(), 2);
    assert!(s.timer_action(remote.id, TimerAction::Pause));
    remote.version = Some(2);
    remote.ended_at = Some(s.now);
    let ticket = reading(&mut s);
    deliver(&mut s, ticket, profile, vec![remote.clone(), local]);
    assert_eq!(s.event(remote.id), Some(remote.clone()));
    assert!(!s.timer_action(remote.id, TimerAction::Resume));
    assert_eq!(s.journal.outbox.len(), 1);
}

#[test]
fn simultaneous_start_and_superseded_receipt_never_replace_the_server_timer() {
    let (mut s, profile, remote) = family();
    s.quick(Kind::Sleep);
    let pending = s.journal.outbox[0].clone();
    let ticket = reading(&mut s);
    deliver(&mut s, ticket, profile, vec![remote.clone()]);
    assert_eq!(s.events(), std::slice::from_ref(&remote));
    s.respond(
        Request::Write(Box::new(pending), s.now),
        Reply::Superseded,
        &mut Tx::default(),
    );
    assert!(s.journal.outbox.is_empty());
    assert!(
        s.requests
            .iter()
            .any(|r| matches!(r, Request::Recent(id) if *id == remote.baby_id))
    );
    assert_eq!(s.events(), [remote]);
}

#[test]
fn deletion_beats_a_delayed_acknowledgement_even_after_an_echoed_start() {
    let (mut s, profile, _) = family();
    s.quick(Kind::Sleep);
    let pending = s.journal.outbox[0].clone();
    let mut row = pending.change.event().clone();
    row.version = Some(1);
    let ticket = reading(&mut s);
    deliver(&mut s, ticket, profile.clone(), vec![row.clone()]);
    assert_eq!(s.events().len(), 1);
    let ticket = reading(&mut s);
    deliver(&mut s, ticket, profile, vec![]);
    assert!(s.events().is_empty());
    assert_eq!(s.journal.outbox.len(), 1);
    s.respond(
        Request::Write(Box::new(pending), s.now),
        Reply::Written(Some(row)),
        &mut Tx::default(),
    );
    assert!(s.events().is_empty() && s.journal.outbox.is_empty());
}

#[test]
fn another_caregivers_fast_clock_does_not_postpone_a_stop() {
    let (mut s, profile, mut row) = family();
    let now = s.now;
    row.started_at += TimeDelta::minutes(2);
    let ticket = reading(&mut s);
    deliver(&mut s, ticket, profile, vec![row.clone()]);
    assert!(s.timer_action(row.id, TimerAction::Finish));
    assert_eq!(s.now, now);
    let stop = s.journal.ready(now).unwrap().change.event();
    assert_eq!(stop.ended_at, Some(row.started_at));
}

#[test]
fn hidden_observation_needs_android_timer_permission_and_a_matching_household() {
    use crate::platform::Os;

    let hidden = Tx {
        window_hidden: true,
        ..Tx::default()
    };
    let (mut s, _, _) = family();
    s.os = Os::Android;
    s.web = "https://my-server.example.test".parse().unwrap();
    s.owner.as_mut().unwrap().server.web = s.web.clone();
    assert!(!s.observation_enabled(&hidden));
    s.timers_allowed = Some(true);
    assert!(s.observation_enabled(&hidden));
    s.journal.prefs.partner_push = true;
    s.push_status = "ready";
    assert!(!s.observation_enabled(&hidden));
    assert!(s.observation_enabled(&Tx::default()));
    s.push_status = "failed";
    assert!(s.observation_enabled(&hidden));
    s.network_changed(false);
    assert!(!s.observation_enabled(&hidden));
    s.network_changed(true);
    assert!(s.observation_enabled(&hidden));
    s.timers_allowed = Some(false);
    assert!(!s.observation_enabled(&hidden));
    assert!(s.observation_enabled(&Tx::default()));
    s.timers_allowed = Some(true);
    for os in [Os::Ios, Os::Browser, Os::Desktop] {
        s.os = os;
        assert!(!s.observation_enabled(&hidden));
    }
    s.os = Os::Android;
    s.journal.prefs.station = true;
    assert!(!s.observation_enabled(&hidden));
    s.journal.prefs.station = false;
    s.journal.prefs.timers.clear();
    assert!(!s.observation_enabled(&hidden));
    s.journal.prefs.timers.push(Kind::Sleep);
    s.web = "https://other.example.test".parse().unwrap();
    assert!(!s.observation_enabled(&hidden));
    s.web = s.owner.as_ref().unwrap().server.web.clone();
    s.submit(Request::SignOut);
    assert!(!s.observation_enabled(&hidden));
}

#[test]
fn timer_push_only_refreshes_the_registered_family_and_never_edits_the_log() {
    let (mut s, _, _) = family();
    s.os = crate::platform::Os::Android;
    s.timers_allowed = Some(true);
    assert!(!s.control("timer-wake"));
    s.journal.prefs.partner_push = true;
    let scope = s.shown_controls()["pushScope"].clone();
    assert!(scope.is_string());
    let payload = serde_json::json!({"scope":scope,"topic":"upAbCdEf123456"}).to_string();
    s.register_push(&payload);
    let Some(Request::TimerPush(_, body)) = s.requests.pop_back() else {
        panic!("missing registration")
    };
    assert_eq!(
        body["household"],
        s.journal
            .profile
            .as_ref()
            .unwrap()
            .my_household
            .as_ref()
            .unwrap()
            .id
            .to_string()
    );
    s.next_refresh = s.now + TimeDelta::minutes(10);
    assert!(s.control("timer-wake"));
    assert_eq!(s.next_refresh, s.now);
    assert!(s.journal.outbox.is_empty());
    s.journal
        .profile
        .as_mut()
        .unwrap()
        .my_household
        .as_mut()
        .unwrap()
        .id = Id::new_v4();
    s.register_push(&payload);
    assert!(s.requests.is_empty());
    s.journal.prefs.partner_push = false;
    assert!(!s.control("timer-wake"));
    s.register_push("off");
    assert!(
        matches!(s.requests.pop_back(),Some(Request::TimerPush(_,body)) if body["topic"].is_null())
    );
}

#[test]
fn self_hosted_push_requires_consent_for_this_project_and_permission() {
    use crate::platform::Os;
    let mut s = State::default();
    scenes::partner_timers(&mut s, Os::Android, scenes::PartnerSetup::Ask);
    assert!(s.needs_push_choice());
    assert!(s.shown_controls()["firebase"].is_null());
    assert_eq!(s.shown_controls()["askNotifications"], false);
    s.choose_push(true);
    let snapshot = s.shown_controls();
    assert!(snapshot["firebase"]["appId"].is_string());
    let registration=serde_json::json!({"scope":snapshot["pushScope"],"topic":Id::new_v4(),"appId":snapshot["firebase"]["appId"],"fid":"sample"}).to_string();
    s.register_push(&registration);
    assert!(
        matches!(s.requests.pop_back(),Some(Request::TimerPush(_,body)) if body["fid"]=="sample" && body["auth"].is_null())
    );
    s.timers_allowed = Some(false);
    assert!(s.shown_controls()["pushScope"].is_null());
    s.timers_allowed = Some(true);
    s.delivery
        .as_mut()
        .unwrap()
        .fcm
        .as_mut()
        .unwrap()
        .app_id
        .push('a');
    s.register_push(&registration);
    assert!(s.needs_push_choice() && s.shown_controls()["firebase"].is_null());
    assert!(
        !s.requests
            .iter()
            .any(|r| matches!(r, Request::TimerPush(..)))
    );
    s.choose_push(false);
    assert!(!s.needs_push_choice());
    assert!(!s.control("timer-wake"));
}

#[test]
fn only_the_official_server_can_default_to_push_and_a_disabled_server_cannot_register() {
    use crate::platform::Os;
    for os in [Os::Android, Os::Ios] {
        let mut s = State::default();
        scenes::partner_timers(&mut s, os, scenes::PartnerSetup::Hosted);
        assert!(s.uses_server_push() && !s.needs_push_choice());
        assert!(s.push_scope().is_some());
        s.owner.as_mut().unwrap().server.api = "https://api.bubsie.app.example.test/graphql"
            .parse()
            .unwrap();
        assert!(s.needs_push_choice() && s.push_scope().is_none());
        s.choose_push(true);
        s.journal.prefs.station = true;
        assert!(s.push_scope().is_none());
        s.journal.prefs.station = false;
        s.delivery.as_mut().unwrap().apple = None;
        s.delivery.as_mut().unwrap().fcm = None;
        assert!(s.push_scope().is_none());
    }
}

#[test]
fn live_activity_registration_follows_consent_and_cannot_switch_to_a_relay_silently() {
    use crate::platform::Os;
    let mut s = State::default();
    scenes::partner_timers(&mut s, Os::Ios, scenes::PartnerSetup::Ask);
    s.apple_push_supported = false;
    assert!(!s.needs_push_choice());
    s.apple_push_supported = true;
    s.delivery.as_mut().unwrap().apple = Some(crate::api::AppleDelivery::Direct);
    s.choose_push(true);
    s.toggle_timer(Kind::Pump);
    let raw = crate::app::shortcuts::bridge::activity_snapshot(&s);
    let owner = s.owner.as_ref().unwrap();
    let household = s
        .journal
        .profile
        .as_ref()
        .unwrap()
        .my_household
        .as_ref()
        .unwrap();
    assert!(!raw.contains(owner.server.web.as_str()));
    assert!(!raw.contains(owner.server.api.as_str()));
    assert!(!raw.contains(&owner.user.to_string()));
    assert!(!raw.contains(&household.id.to_string()));
    let snapshot: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let payload=serde_json::json!({"scope":snapshot["pushScope"],"topic":Id::new_v4(),"apple":{"startToken":"sample"}}).to_string();
    s.register_push(&payload);
    let Some(Request::TimerPush(_, body)) = s.requests.pop_back() else {
        panic!("missing activity registration")
    };
    let data: serde_json::Value = serde_json::from_str(body["apple"].as_str().unwrap()).unwrap();
    assert_eq!(data["mode"], "direct");
    assert_eq!(data["kinds"], serde_json::json!(["sleep", "feed"]));
    s.delivery.as_mut().unwrap().apple = Some(crate::api::AppleDelivery::Relay);
    assert!(s.needs_push_choice());
    s.register_push(&payload);
    assert!(
        !s.requests
            .iter()
            .any(|r| matches!(r, Request::TimerPush(..)))
    );
}
