use std::sync::mpsc::{self, Receiver, Sender};

use rune::Waker;

use crate::{
    api::{Api, Error, Reply, Request},
    storage::{Local, Vault},
};

pub enum Notice {
    #[cfg(target_os = "android")]
    Control(String),
    Response(Box<Result<Reply, Error>>),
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
    jobs: Sender<Request>,
    #[cfg(not(target_arch = "wasm32"))]
    snapshots: Sender<(u64, Local)>,
    #[cfg(target_arch = "wasm32")]
    api: std::rc::Rc<std::cell::Cell<Option<Api>>>,
    #[cfg(target_arch = "wasm32")]
    vault: Vault,
}

impl Engine {
    pub fn new(vault: Vault, wake: Waker) -> Self {
        let (sender, notices) = mpsc::channel();
        let inbox = Inbox { sender, wake };
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (jobs, requests) = mpsc::channel();
            let (snapshots, writes) = mpsc::channel();
            let sink = inbox.clone();
            let credentials = vault.clone();
            std::thread::spawn(move || {
                let mut api = Api::new(credentials);
                for request in requests {
                    let result = pollster::block_on(api.run(&request));
                    sink.deliver(Notice::Response(Box::new(result)));
                }
            });
            let sink = inbox.clone();
            std::thread::spawn(move || {
                for (revision, snapshot) in writes {
                    sink.deliver(Notice::Stored(revision, vault.save(&snapshot).is_ok()));
                }
            });
            Self {
                notices,
                inbox,
                jobs,
                snapshots,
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
        if self.jobs.send(request).is_err() {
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

    pub fn store(&self, revision: u64, local: Local) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.snapshots.send((revision, local)).is_err() {
            self.inbox.deliver(Notice::Stored(revision, false));
        }
        #[cfg(target_arch = "wasm32")]
        self.inbox
            .deliver(Notice::Stored(revision, self.vault.save(&local).is_ok()));
    }

    pub fn take(&self) -> Option<Notice> {
        self.notices.try_recv().ok()
    }
}
