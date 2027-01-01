use std::{
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use rune::Tx;
use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::{
    app::TimerAction,
    engine::Engine,
    live_tests::{client, run, verify},
    model::{Details, Feed, Kind, Side},
    storage::Vault,
};

struct Client {
    state: State,
    wake: mpsc::Receiver<()>,
    hidden: bool,
}

impl Client {
    fn restore(vault: Vault) -> Self {
        let (sender, wake) = mpsc::sync_channel(1);
        let engine = Engine::new(
            vault,
            Arc::new(move || {
                let _ = sender.try_send(());
            }),
        );
        let mut state = State {
            engine: Some(engine),
            ..State::default()
        };
        state.enqueue(Request::Restore);
        let mut client = Self {
            state,
            wake,
            hidden: false,
        };
        client.until(|s| {
            s.ready()
                && s.live.cursor.is_some()
                && s.live.ticket.is_some()
                && !s.live.reading
                && s.current.is_none()
                && s.requests.is_empty()
        });
        client
    }

    fn until(&mut self, ready: impl Fn(&State) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let mut tx = Tx {
                window_hidden: self.hidden,
                ..Tx::default()
            };
            self.state.poll(0., &mut tx);
            if ready(&self.state) {
                return;
            }
            self.wake
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("caregiver update did not wake Rune before the normal refresh");
        }
    }

    fn flush(&mut self) {
        self.until(|s| s.journal.outbox.is_empty());
    }
}

#[test]
fn two_caregivers_share_the_same_timer_before_the_next_refresh() {
    let temp = TempDir::new().unwrap();
    let (mut first, a) = client(&temp, "first");
    let (mut second, b) = client(&temp, "second");
    let email = format!("{}@example.test", Id::new_v4());
    let partner = format!("{}@example.test", Id::new_v4());
    run(&mut first, Request::SendLink(email.clone()));
    verify(&mut first, &email);
    run(&mut first, Request::CreateHousehold);
    run(
        &mut first,
        Request::SaveBaby {
            id: None,
            fields: json!({"name":"River","birthDate":"2026-01-17"}),
        },
    );
    run(&mut first, Request::Invite(partner.clone()));
    let code = verify(&mut second, &partner).unwrap();
    run(&mut second, Request::Join(code));

    let mut a = Client::restore(a);
    let mut b = Client::restore(b);
    assert_ne!(
        a.state.owner.as_ref().unwrap().user,
        b.state.owner.as_ref().unwrap().user
    );
    let refresh = (a.state.next_refresh, b.state.next_refresh);
    let start = Instant::now();
    a.state.quick(Kind::Sleep);
    let id = a.state.events()[0].id;
    a.flush();
    b.until(|s| {
        s.event(id)
            .is_some_and(|e| e.running() && e.version == Some(1))
    });
    let start_delay = start.elapsed();

    let finish = Instant::now();
    b.state.stop(id);
    b.flush();
    a.until(|s| {
        s.event(id)
            .is_some_and(|e| !e.active_timer() && e.version == Some(2))
    });
    let stop_delay = finish.elapsed();
    assert!(start_delay < Duration::from_secs(8) && stop_delay < Duration::from_secs(8));
    assert_eq!(a.state.events(), b.state.events());
    assert_eq!(a.state.events().len(), 1);
    assert_eq!(refresh, (a.state.next_refresh, b.state.next_refresh));
    eprintln!("Rune caregiver start {start_delay:?}, stop {stop_delay:?}");

    a.state.quick(Kind::Feed);
    let left = a.state.events()[0].id;
    a.flush();
    b.until(|s| s.event(left).is_some_and(|e| e.running()));
    assert!(b.state.timer_action(left, TimerAction::Switch));
    b.flush();
    let right = b.state.events()[0].id;
    a.until(|s| {
        s.event(right).is_some_and(|e| {
            e.running()
                && matches!(
                    e.details,
                    Details::Feed {
                        feed: Feed::Breast {
                            side: Some(Side::Right)
                        },
                        ..
                    }
                )
        })
    });
    assert!(a.state.timer_action(right, TimerAction::Pause));
    a.flush();
    b.until(|s| s.event(right).is_some_and(|e| e.paused));
    let end = b.state.event(right).unwrap().ended_at;
    assert!(b.state.timer_action(right, TimerAction::Finish));
    assert!(!b.state.timer_action(right, TimerAction::Finish));
    b.flush();
    a.until(|s| {
        s.event(right)
            .is_some_and(|e| !e.active_timer() && e.ended_at == end)
    });
    assert_eq!(a.state.events().len(), 3);
    assert_eq!(a.state.events(), b.state.events());

    let baby = a.state.journal.selected.unwrap();
    b.state.network_changed(false);
    a.state.quick(Kind::Sleep);
    let asleep = a.state.events().iter().find(|e| e.running()).unwrap().id;
    a.flush();
    assert!(a.state.timer_action(asleep, TimerAction::Pause));
    a.flush();
    assert!(b.state.event(asleep).is_none());
    b.state.network_changed(true);
    b.until(|s| s.event(asleep).is_some_and(|e| e.paused));
    run(
        &mut first,
        Request::Archive(baby, "River".into(), Some("River".into())),
    );
    b.until(|s| s.journal.selected.is_none() && !s.journal.recent.contains_key(&baby));
    assert!(!b.state.timer_action(asleep, TimerAction::Resume));
    run(&mut first, Request::Archive(baby, "River".into(), None));
    b.until(|s| s.ready() && s.event(asleep).is_some_and(|e| !e.active_timer()));
    assert_eq!(b.state.events().len(), 4);

    // Only the existing household observer can wake the hidden partner.
    b.state.os = crate::platform::Os::Android;
    b.state.timers_allowed = Some(true);
    b.hidden = true;
    let fallback = b.state.now + TimeDelta::minutes(10);
    b.state.next_refresh = fallback;
    b.until(|s| {
        s.live.ticket.is_some() && !s.live.reading && s.current.is_none() && s.requests.is_empty()
    });
    let start = Instant::now();
    a.until(|s| s.ready() && s.event(asleep).is_some_and(|e| !e.active_timer()));
    a.state.quick(Kind::Sleep);
    let id = a.state.events().iter().find(|e| e.running()).unwrap().id;
    a.flush();
    b.until(|s| s.event(id).is_some_and(|e| e.running()));
    let start_delay = start.elapsed();
    let tag = format!("{}/sleep", b.state.control_scope(baby).unwrap());
    let notification = &b.state.shown_controls()["timers"][&tag];
    assert_eq!(notification["canPin"], true);
    assert_eq!(notification["liveUpdate"], false);
    assert_eq!(notification["kind"], "sleep");
    let finish = Instant::now();
    a.state.stop(id);
    a.flush();
    b.until(|s| s.event(id).is_some_and(|e| !e.active_timer()));
    assert!(b.state.shown_controls()["timers"][&tag].is_null());
    assert_eq!(b.state.next_refresh, fallback);
    eprintln!(
        "Hidden caregiver start {start_delay:?}, stop {:?}",
        finish.elapsed()
    );

    // A missed stop must clear a previously posted timer on reconnection.
    a.state.quick(Kind::Sleep);
    let next = a.state.events().iter().find(|e| e.running()).unwrap().id;
    a.flush();
    b.until(|s| s.event(next).is_some_and(|e| e.running()));
    assert!(b.state.shown_controls()["timers"][&tag].is_object());
    b.state.network_changed(false);
    a.state.stop(next);
    a.flush();
    b.state.network_changed(true);
    b.until(|s| s.event(next).is_some_and(|e| !e.active_timer()));
    assert!(b.state.shown_controls()["timers"][&tag].is_null());
    b.state.journal.prefs.timers.clear();
    b.until(|s| s.live.ticket.is_none());
}
