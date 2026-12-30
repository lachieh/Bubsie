use std::sync::mpsc::{self, Receiver, Sender};

use rune::Waker;

use crate::{
    api::{Api, Error, Observation, Observe, Reply, Request},
    model::Id,
    storage::{Local, Owner, Vault},
};

pub enum Notice {
    Picked(i64, Option<String>),
    #[cfg(not(target_arch = "wasm32"))]
    Clock(i64),
    #[cfg(target_os = "android")]
    Control(String),
    Response(Box<Result<Reply, Error>>),
    Observed(Id, Box<Result<Observation, Error>>),
    Stored(u64, bool),
    #[cfg(target_arch = "wasm32")]
    Browser(String),
    #[cfg(any(target_os = "ios", target_os = "android"))]
    AutofillOptions(i64, String),
    #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
    Autofilled(i64, String),
    Credential(Result<String, String>),
}

#[derive(Clone)]
pub struct Inbox {
    sender: Sender<Notice>,
    wake: Waker,
}

impl Inbox {
    #[cfg(target_os = "android")]
    pub fn same_host(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.wake, &other.wake)
    }

    #[cfg(target_os = "android")]
    pub fn wake(&self) {
        (self.wake)();
    }

    pub fn deliver(&self, notice: Notice) {
        if self.sender.send(notice).is_ok() {
            (self.wake)();
        }
    }
}

pub struct Engine {
    notices: Receiver<Notice>,
    pub inbox: Inbox,
    #[cfg(not(target_arch = "wasm32"))]
    jobs: Sender<Job>,

    #[cfg(target_arch = "wasm32")]
    api: std::rc::Rc<std::cell::Cell<Option<Api>>>,
    vault: Vault,
}

#[cfg(not(target_arch = "wasm32"))]
enum Job {
    Request(Request),
    RememberEmail(Option<crate::storage::SignInEmail>),
}

impl Engine {
    pub fn new(vault: Vault, wake: Waker) -> Self {
        let (sender, notices) = mpsc::channel();
        let inbox = Inbox { sender, wake };
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (jobs, requests) = mpsc::channel();

            let sink = inbox.clone();
            let credentials = vault.clone();
            std::thread::spawn(move || {
                let mut api = Api::new(credentials.clone());
                for job in requests {
                    let request = match job {
                        Job::Request(request) => request,
                        Job::RememberEmail(mail) => {
                            credentials.remember_email(mail.as_ref());
                            continue;
                        }
                    };
                    let result = pollster::block_on(api.run(&request));
                    if let Some(offset) = api.clock_offset.take() {
                        sink.deliver(Notice::Clock(offset));
                    }
                    sink.deliver(Notice::Response(Box::new(result)));
                }
            });
            Self {
                notices,
                inbox,
                jobs,
                vault,
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let api = std::rc::Rc::new(std::cell::Cell::new(Some(Api::new(vault.clone()))));
            Self {
                notices,
                inbox,
                api,
                vault,
            }
        }
    }

    pub fn start(&self, request: Request) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.jobs.send(Job::Request(request)).is_err() {
            self.inbox
                .deliver(Notice::Response(Box::new(Err(Error::Unavailable))));
        }
        #[cfg(target_arch = "wasm32")]
        {
            let slot = self.api.clone();
            let mut api = slot.take().expect("requests are sequential");
            let inbox = self.inbox.clone();
            js_sys::futures::spawn_local(async move {
                let result = api.run(&request).await;
                slot.set(Some(api));
                inbox.deliver(Notice::Response(Box::new(result)));
            });
        }
    }

    pub fn observe(&self, id: Id, owner: Owner, request: Observe) {
        let vault = self.vault.clone();
        let inbox = self.inbox.clone();
        let run = move || async move {
            let result = Api::new(vault).observe(&owner, request).await;
            inbox.deliver(Notice::Observed(id, Box::new(result)));
        };
        #[cfg(not(target_arch = "wasm32"))]
        if std::thread::Builder::new()
            .spawn(move || pollster::block_on(run()))
            .is_err()
        {
            self.inbox
                .deliver(Notice::Observed(id, Box::new(Err(Error::Unavailable))));
        }
        #[cfg(target_arch = "wasm32")]
        js_sys::futures::spawn_local(run());
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn remember_email(&self, mail: Option<&crate::storage::SignInEmail>) {
        let _ = self.jobs.send(Job::RememberEmail(mail.cloned()));
    }

    pub fn store(&self, revision: u64, local: Local) -> bool {
        let saved = self.vault.save(&local).is_ok();
        self.inbox.deliver(Notice::Stored(revision, saved));
        saved
    }

    pub fn take(&self) -> Option<Notice> {
        self.notices.try_recv().ok()
    }
}
