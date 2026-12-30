//! The browser supplies Fetch, WebAuthn and per-tab storage. All rendering,
//! accessibility nodes, navigation and sync decisions stay in the Rune app.
use std::io;

use serde::Deserialize;
use serde_json::{Value, json};
use url::Url;
use wasm_bindgen::prelude::*;

use crate::{
    api::{self, Error},
    app::Transfer,
    journal::Pending,
    previous_web::{Saved, Unsent},
    storage::{Local, Owner, Session},
};

#[wasm_bindgen(module = "/web/platform.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    pub fn pick(label: &str, value: &str, max: Option<&str>) -> Result<js_sys::Promise, JsValue>;
    #[wasm_bindgen(catch)]
    async fn request(
        url: &str,
        token: Option<String>,
        body: Option<String>,
        timeout_ms: u32,
        watch: bool,
    ) -> Result<JsValue, JsValue>;
    fn origin() -> String;
    #[wasm_bindgen(js_name = savedLoginServer)]
    fn saved_login_server() -> Option<String>;
    #[wasm_bindgen(catch, js_name = saveLoginServer)]
    pub fn save_login_server(address: &str) -> Result<(), JsValue>;
    pub fn installation() -> String;
    pub fn install();
    pub fn incoming() -> String;
    #[wasm_bindgen(js_name = confirmTransfer)]
    pub async fn confirm_transfer(from: &str, code: &str);
    #[wasm_bindgen(catch, js_name = rememberDestination)]
    pub fn remember_destination(path: &str) -> Result<(), JsValue>;
    #[wasm_bindgen(catch, js_name = shareDestination)]
    pub fn share_destination(email: &str) -> Result<(), JsValue>;
    #[wasm_bindgen(catch, js_name = takeDestination)]
    pub fn take_destination(verified: bool) -> Result<Option<String>, JsValue>;
    pub fn navigate(path: &str, depth: usize);
    pub fn appearance(scheme: &str);
    pub fn vibrate();
    #[wasm_bindgen(js_name = listen)]
    fn add_listeners(callback: JsValue);
    #[wasm_bindgen(catch)]
    async fn prepare() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = selectQueue)]
    async fn select_queue(owner: &str) -> Result<JsValue, JsValue>;
    pub fn recover();
    #[wasm_bindgen(catch)]
    fn recoverable() -> Result<String, JsValue>;
    #[wasm_bindgen(catch, js_name = lockSession)]
    async fn lock_session() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = lockDeletion)]
    async fn lock_deletion() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = lockPreviousWeb)]
    async fn lock_previous_web() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = readPreviousWeb)]
    fn read_previous_web() -> Result<Option<String>, JsValue>;
    #[wasm_bindgen(js_name = retirePreviousWeb)]
    pub fn retire_previous_web();
    #[wasm_bindgen(catch, js_name = readSession)]
    fn read_session() -> Result<Option<String>, JsValue>;
    #[wasm_bindgen(catch, js_name = writeSession)]
    fn write_session(value: Option<String>) -> Result<(), JsValue>;
    #[wasm_bindgen(catch, js_name = accountDeleted)]
    fn account_deleted(user: &str) -> Result<(), JsValue>;
    #[wasm_bindgen(catch, js_name = readLocal)]
    fn read_local() -> Result<Option<String>, JsValue>;
    #[wasm_bindgen(catch, js_name = writeLocal)]
    fn write_local(value: &str) -> Result<(), JsValue>;
    #[wasm_bindgen(catch)]
    pub async fn passkey(register: bool, options: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = beginAutofill)]
    fn begin_autofill() -> JsValue;
    #[wasm_bindgen(js_name = endAutofill)]
    fn end_autofill(controller: &JsValue);
    #[wasm_bindgen(catch, js_name = canAutofill)]
    async fn can_autofill(controller: &JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    async fn suggest(controller: &JsValue, options: &str) -> Result<JsValue, JsValue>;
    pub fn chime();
}

pub struct Autofill {
    pub id: i64,
    controller: JsValue,
}

impl Autofill {
    pub fn start(web: Url, inbox: crate::engine::Inbox) -> Self {
        let id = crate::platform::next_prompt();
        let controller = begin_autofill();
        let offer = Self {
            id,
            controller: controller.clone(),
        };
        wasm_bindgen_futures::spawn_local(async move {
            if can_autofill(&controller).await.ok() != Some(JsValue::TRUE) {
                return;
            }
            if let Some(options) = api::Api::autofill(web).await
                && let Ok(result) = suggest(&controller, &options).await
                && let Some(response) = result.as_string()
            {
                inbox.deliver(crate::engine::Notice::Autofilled(id, response));
            }
        });
        offer
    }
}

impl Drop for Autofill {
    fn drop(&mut self) {
        end_autofill(&self.controller);
    }
}

impl Transfer {
    pub fn incoming(url: &Url) -> Option<Self> {
        let mut fields = url::form_urlencoded::parse(url.fragment()?.as_bytes());
        let (_, value) = fields.next().filter(|(key, _)| key == "station")?;
        let code = crate::forms::device_code(&value)?;
        let (_, source) = fields.next().filter(|(key, _)| key == "from")?;
        let from = api::origin(&source).ok()?;
        if from.origin() == url.origin() || fields.next().is_some() {
            return None;
        }
        Some(Self::Arrive { from, code })
    }

    pub fn accept(self, s: &mut crate::State, tx: &mut rune::Tx) {
        match self {
            Self::Leave { to, code } => {
                let mut url = to.join("/auth/device").expect("Bubsie origin");
                let source = s.web.origin().ascii_serialization();
                let fragment = url::form_urlencoded::Serializer::new(String::new())
                    .append_pair("station", &code)
                    .append_pair("from", &source)
                    .finish();
                url.set_fragment(Some(&fragment));
                if tx.open_url_same_tab_redacted(url.as_str()).is_err() {
                    s.warn("Open your server on this station to set up a new code.");
                }
            }
            Self::Arrive { from, code } => {
                s.submit(api::Request::RegisterStation { code, from });
            }
        }
    }
}

pub fn listen(inbox: crate::engine::Inbox) {
    let callback = Closure::<dyn Fn(String)>::new(move |event| {
        inbox.deliver(crate::engine::Notice::Browser(event))
    });
    add_listeners(callback.into_js_value());
}

pub fn origin_url() -> Url {
    Url::parse(&origin()).expect("Rune requires an HTTP origin")
}

pub fn preferred_server() -> Option<Url> {
    api::origin(&saved_login_server()?).ok()
}

pub async fn fetch(
    url: &Url,
    token: Option<&str>,
    body: Option<Value>,
    watch: bool,
) -> Result<Value, Error> {
    let reply = request(
        url.as_str(),
        token.map(str::to_owned),
        body.map(|v| v.to_string()),
        if watch {
            api::WATCH_MS
        } else {
            api::REQUEST_MS
        },
        watch,
    )
    .await
    .map_err(|_| Error::Unavailable)?;
    let (status, data): (u16, Value) =
        serde_json::from_str(&reply.as_string().ok_or(Error::Unavailable)?)
            .map_err(|_| Error::Unavailable)?;
    if url.path() == "/.well-known/config" {
        if status == 200 {
            Ok(data)
        } else {
            Err(Error::Unavailable)
        }
    } else {
        api::decode(status, data)
    }
}

pub struct SessionLock(js_sys::Function);

impl SessionLock {
    pub async fn acquire() -> Result<Self, Error> {
        Self::held(lock_session().await)
    }

    pub async fn deletion() -> Result<Self, Error> {
        Self::held(lock_deletion().await)
    }

    pub async fn previous_web() -> Result<Self, Error> {
        Self::held(lock_previous_web().await)
    }

    fn held(release: Result<JsValue, JsValue>) -> Result<Self, Error> {
        release
            .ok()
            .and_then(|release| release.dyn_into().ok())
            .map(Self)
            .ok_or(Error::Unavailable)
    }
}

impl Drop for SessionLock {
    fn drop(&mut self) {
        let _ = self.0.call0(&JsValue::UNDEFINED);
    }
}

#[derive(Clone)]
pub struct Vault;

const UNAVAILABLE: &str = "Allow site storage to keep your sign-in and offline logs.";

impl Vault {
    pub fn system() -> Option<Self> {
        Some(Self)
    }
    pub async fn prepare(&self) -> Result<(), Error> {
        prepare()
            .await
            .map(|_| ())
            .map_err(|_| Error::Invalid(UNAVAILABLE))
    }
    pub async fn select_queue(&self, owner: &Owner) -> Result<(), Error> {
        select_queue(&json!(owner).to_string())
            .await
            .map(|_| ())
            .map_err(|_| Error::Invalid(UNAVAILABLE))
    }
    pub fn read_session(&self) -> Result<Option<Session>, &'static str> {
        read_session()
            .map_err(|_| UNAVAILABLE)?
            .map(|s| serde_json::from_str(&s).map_err(|_| UNAVAILABLE))
            .transpose()
    }
    pub fn save_session(&self, session: &Session) -> Result<(), &'static str> {
        write_session(Some(json!(session).to_string())).map_err(|_| UNAVAILABLE)
    }
    pub fn clear_session(&self) -> Result<(), &'static str> {
        write_session(None).map_err(|_| UNAVAILABLE)
    }
    pub fn forget_deleted(&self, owner: &Owner) -> io::Result<()> {
        account_deleted(&owner.user.to_string()).map_err(|_| io::Error::other(UNAVAILABLE))
    }
    pub fn read(&self) -> io::Result<Local> {
        read_local()
            .map_err(|_| io::Error::other(UNAVAILABLE))?
            .map(|s| serde_json::from_str(&s).map_err(io::Error::other))
            .unwrap_or_else(|| Ok(Local::default()))
    }
    pub fn save(&self, local: &Local) -> io::Result<()> {
        write_local(&serde_json::to_string(local)?).map_err(|_| io::Error::other(UNAVAILABLE))
    }
}

pub fn previous_web() -> Result<Option<Saved>, Error> {
    let raw = read_previous_web().map_err(|_| Error::Invalid(UNAVAILABLE))?;
    Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recovered {
    pub pending: Vec<Pending>,
    previous_web: Vec<Value>,
}

impl Recovered {
    pub fn read() -> Result<Self, &'static str> {
        let raw = recoverable().map_err(|_| UNAVAILABLE)?;
        serde_json::from_str(&raw).map_err(|_| "Couldn’t read some unsaved entries in another tab.")
    }

    pub fn unsent(&self) -> Vec<Unsent> {
        self.previous_web
            .iter()
            .filter_map(|entry| Unsent::deserialize(entry).ok())
            .collect()
    }
}
