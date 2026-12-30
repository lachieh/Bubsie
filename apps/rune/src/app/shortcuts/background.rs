//! An authenticated app intent can launch the host before UIKit connects a scene.
//! The main thread owns one State. Attaching the window moves that State, including
//! the API worker, in-flight commands and unsynced changes, into Rune.

use super::{State, bridge};
use crate::storage::Vault;
use std::{cell::RefCell, sync::Arc};

thread_local! {
    static BACKGROUND: RefCell<Option<State>> = const { RefCell::new(None) };
}

#[cfg(target_os = "ios")]
pub(in crate::app) fn attach(state: &mut State, wake: rune::Waker) -> bool {
    let _ = bridge::WAKE.set(wake);
    adopt(state)
}

fn adopt(state: &mut State) -> bool {
    let Some(mut running) = BACKGROUND.take() else {
        return false;
    };
    // The window hasn't seen any settings applied to the background Tx.
    running.appearance = None;
    running.hold_screen = false;
    *state = running;
    true
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn bubsie_poll_background(wake: extern "C" fn()) {
    if let Some(window) = bridge::WAKE.get() {
        window();
        return;
    }
    poll(
        Vault::system,
        Arc::new(move || {
            if let Some(window) = bridge::WAKE.get() {
                window();
            } else {
                wake();
            }
        }),
    );
}

fn poll(open: impl FnOnce() -> Option<Vault>, wake: rune::Waker) {
    BACKGROUND.with_borrow_mut(|slot| {
        if slot.is_none() {
            let Some(vault) = open() else {
                bridge::reject_pending();
                return;
            };
            let mut state = State::default();
            state.start_engine(vault, wake);
            *slot = Some(state);
        }
        if let Some(state) = slot {
            // A default Tx reports a visible window. A cold intent must not
            // start the foreground household watcher before UIKit connects.
            let mut tx = rune::Tx {
                window_hidden: true,
                ..Default::default()
            };
            state.poll(0., &mut tx);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        app::shortcuts::bridge::{reply, submit, submit_voice, test_bridge},
        model::Id,
        scenes,
        storage::{Local, Server, Session, Tokens},
    };
    use std::{net::TcpListener, sync::mpsc, time::Duration};

    extern "C" fn unlocked(_: u64) -> bool {
        true
    }

    #[test]
    fn cold_intents_and_a_connecting_window_share_one_journal() {
        let _guard = test_bridge();
        for attach_early in [false, true] {
            // Close the recent and profile connections to exercise a real
            // offline restore, including the API worker's asynchronous wakes.
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let api = format!("http://{}/graphql", listener.local_addr().unwrap());
            let server = std::thread::spawn(move || {
                for stream in listener.incoming().take(2) {
                    drop(stream.unwrap());
                }
            });
            let dir = tempfile::tempdir().unwrap();
            let vault = Vault::isolated(dir.path().to_owned());
            let mut original = State::default();
            scenes::today(&mut original);
            original.web = "https://family.example.test".parse().unwrap();
            let session = Session {
                id: Id::new_v4(),
                server: Server {
                    web: original.web.clone(),
                    api: api.parse().unwrap(),
                },
                tokens: Tokens {
                    token: "test".into(),
                    refresh_token: "test".into(),
                    user: original.journal.profile.as_ref().unwrap().me.clone(),
                },
            };
            original.owner = Some(session.owner());
            vault.save_session(&session).unwrap();
            vault
                .save(&Local {
                    owner: original.owner.clone(),
                    journal: original.journal.snapshot(),
                    ..Local::default()
                })
                .unwrap();
            let commands = original.controls();
            let id = if attach_early { 2 } else { 1 };
            if attach_early {
                submit(id, "widget", commands["diaper"]["create"].as_str().unwrap());
            } else {
                let scope = commands["scope"].as_str().unwrap();
                submit_voice(id, &format!("{scope}/diaper"), "wet", unlocked);
            }
            let (send, receive) = mpsc::channel();
            let wake: rune::Waker = Arc::new(move || {
                let _ = send.send(());
            });
            let mut window = State::default();
            poll(|| Some(vault.clone()), wake.clone());
            if attach_early {
                assert!(adopt(&mut window));
            }
            // Tests call the bridge explicitly because other tests run in parallel.
            while reply(id).is_none() {
                if attach_early {
                    window.poll(0., &mut rune::Tx::default());
                    bridge::poll(&mut window, false);
                } else {
                    poll(|| panic!("second journal"), wake.clone());
                    BACKGROUND.with_borrow_mut(|slot| bridge::poll(slot.as_mut().unwrap(), false));
                }
                if reply(id).is_none() {
                    receive.recv_timeout(Duration::from_secs(5)).unwrap();
                }
            }
            if !attach_early {
                assert!(reply(id).unwrap().contains("Sync pending"));
                assert!(adopt(&mut window));
            }
            assert!(!adopt(&mut window));
            assert!(reply(id).unwrap().contains("logged"));
            assert!(window.owner == original.owner);
            assert_eq!(window.web, original.web);
            let disk = vault.read().unwrap();
            assert_eq!(disk.journal.outbox.len(), 1);
            assert_eq!(window.journal.outbox[0].id, disk.journal.outbox[0].id);
            server.join().unwrap();
        }
    }
}
