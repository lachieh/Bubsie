//! All writes and token rotation run on one worker. An operation can retry once
//! after a refresh, and an outage never implicitly signs the family out.
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
#[cfg(not(target_arch = "wasm32"))]
use ureq::Agent;
use url::Url;

use crate::{
    journal::{Change, Pending},
    model::{Baby, Event, Id, Instant, Measurement, Passkey, Profile},
    storage::{Local, Owner, Server, Session, SignInEmail, Tokens, Vault},
};

#[cfg(not(target_arch = "wasm32"))]
const HOST: &str = match option_env!("BUBSIE_MOBILE_WEB_URL") {
    Some(web) => web,
    None => "https://bubsie.app",
};

/// The one server that store reviewers sign in to with a password.
const DEMO_HOST: &str = match option_env!("BUBSIE_DEMO_WEB_URL") {
    Some(web) => web,
    None => "https://review.bubsie.app",
};

pub fn is_demo(web: &Url) -> bool {
    origin(DEMO_HOST).is_ok_and(|demo| demo == *web)
}

/// A server whose certificate no public authority vouches for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Untrusted {
    pub address: String,
    pub fingerprint: String,
    /// Another certificate was trusted here before.
    pub changed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Unavailable,
    #[cfg_attr(
        target_arch = "wasm32",
        expect(dead_code, reason = "browsers check certificates")
    )]
    Insecure,
    #[cfg_attr(
        target_arch = "wasm32",
        expect(dead_code, reason = "browsers check certificates")
    )]
    Untrusted(Untrusted),
    Unauthorized,
    Expired,
    Refused(String),
    ServerOutdated,
    Validation(String),
    Invalid(&'static str),
}

impl Error {
    pub fn is_outage(&self) -> bool {
        matches!(
            self,
            Self::Unavailable | Self::Insecure | Self::Untrusted(_) | Self::ServerOutdated
        )
    }

    pub fn message(&self) -> &str {
        match self {
            Self::Unavailable => "Couldn’t reach Bubsie. Check your connection and try again.",
            Self::Insecure => {
                "Your server’s address needs to start with https:// to keep your family’s log private."
            }
            Self::Untrusted(_) => "Bubsie can’t verify this server’s certificate.",
            Self::Unauthorized => "Couldn’t verify your session. Please try again.",
            Self::Expired => "Your session has ended. Sign in again to continue.",
            Self::ServerOutdated => {
                "This server needs an update to work with this version of Bubsie."
            }
            Self::Refused(message) | Self::Validation(message) => message,
            Self::Invalid(message) => message,
        }
    }
}

type Result<T> = std::result::Result<T, Error>;
pub(crate) const REQUEST_MS: u32 = 12_000;
pub(crate) const WATCH_MS: u32 = 26_000;
const BAD_REPLY: Error = Error::Invalid("Bubsie returned an unreadable response. Try again.");
const BAD_SERVER: Error = Error::Invalid("Enter the web address of your Bubsie server.");
const BAD_CODE: Error =
    Error::Invalid("That code has expired or is invalid. Get a new code and try again.");

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCode {
    pub code: String,
    pub expires_at: Instant,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidProject {
    pub app_id: String,
    pub api_key: String,
    pub project_id: String,
    pub relay: bool,
}

impl AndroidProject {
    pub fn route(&self) -> String {
        if self.relay {
            format!("relay:{}", self.app_id)
        } else {
            self.app_id.clone()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AppleDelivery {
    Direct,
    Relay,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TimerDelivery {
    pub apple: Option<AppleDelivery>,
    pub fcm: Option<AndroidProject>,
    pub ntfy: bool,
}

#[derive(Clone)]
pub enum Request {
    Restore,
    SaveServer(Url),
    #[cfg_attr(
        target_arch = "wasm32",
        expect(dead_code, reason = "browsers check certificates")
    )]
    TrustServer(Untrusted),
    SendLink(String),
    Demo {
        email: String,
        password: String,
    },
    Verify(String),
    VerifyCode {
        request_id: Id,
        code: String,
    },
    StartPasskey {
        register: bool,
        email: Option<String>,
    },
    FinishPasskey {
        register: bool,
        response: String,
        nickname: Option<String>,
    },
    Passkeys,
    Revoke(Id),
    SendDeletionCode,
    DeleteAccount(String),
    Device,
    #[cfg(target_arch = "wasm32")]
    RegisterStation {
        code: String,
        from: Url,
    },
    #[cfg(not(target_arch = "wasm32"))]
    MoveStation {
        code: String,
        to: Url,
    },
    Poll(String),
    FinishPairing(Tokens),
    Approve(String),
    Redirect {
        code: String,
        web: Url,
    },
    CheckRedirect(String),
    Profile,
    CreateHousehold,
    Join(String),
    Invite(String),
    Archive(Id, String, Option<String>),
    SaveBaby {
        id: Option<Id>,
        fields: Value,
    },
    Recent(Id),
    #[cfg(any(test, all(target_os = "android", feature = "android-voice")))]
    VoiceHistory {
        ticket: u64,
        baby: Id,
        user: Id,
        household: Id,
        source: crate::assistant::history::Source,
    },
    Range {
        baby: Id,
        start: Instant,
        end: Instant,
    },
    Write(Box<Pending>, Instant),
    Growth(Id),
    SaveMeasurement {
        id: Option<Id>,
        fields: Value,
    },
    DeleteMeasurement(Id),
    #[cfg(any(test, target_os = "android", target_os = "ios"))]
    TimerDelivery(Box<Owner>),
    #[cfg(any(test, target_os = "android", target_os = "ios"))]
    TimerPush(Box<Owner>, Value),
    SignOut,
}

pub enum Reply {
    #[cfg(any(test, target_os = "android", target_os = "ios"))]
    TimerDelivery(TimerDelivery),
    SignedOut(Url),
    AccountDeleted {
        cleanup_failed: bool,
    },
    SignedIn(Owner, Box<Local>),
    ServerSaved(Url),
    #[cfg_attr(
        target_arch = "wasm32",
        expect(dead_code, reason = "browsers check certificates")
    )]
    ServerTrusted,
    SignInEmail(SignInEmail),
    Ok,
    Passkey(String),
    Passkeys(Vec<Passkey>),
    Device(DeviceCode, Url),
    Pending,
    Approved(Tokens),
    Redirected(Url),
    Profile(Profile),
    Baby(Baby),
    Events(Vec<Event>),
    Written(Option<Event>),
    LocalPause(Event),
    Superseded,
    Growth(Vec<Measurement>),
    Measurement(Measurement),
}

pub enum Observe {
    Wait(Option<Id>),
    Read(Option<Id>),
}

pub enum Observation {
    Revision(Option<Id>),
    Snapshot(Profile, Vec<(Id, Vec<Event>)>),
}

fn recent_variables(baby: Id) -> Value {
    json!({"babyId":baby,"limit":crate::journal::RECENT_LIMIT})
}

pub fn origin(value: &str) -> Result<Url> {
    let value = value.trim();
    let (scheme, address) = value.split_once("://").ok_or(BAD_SERVER)?;
    let url = Url::parse(value).map_err(|_| BAD_SERVER)?;
    validate_address(&url)?;
    if !scheme.eq_ignore_ascii_case(url.scheme())
        || address.starts_with('/')
        || value.contains(char::is_whitespace)
        || value.contains('\\')
        || url.query().is_some()
        || url.port() == Some(0)
    {
        return Err(BAD_SERVER);
    }
    Url::parse(&url.origin().ascii_serialization()).map_err(|_| BAD_SERVER)
}

pub fn default_web() -> Url {
    #[cfg(not(target_arch = "wasm32"))]
    return origin(HOST).expect("invalid BUBSIE_MOBILE_WEB_URL");
    #[cfg(target_arch = "wasm32")]
    crate::browser::origin_url()
}

fn validate_address(url: &Url) -> Result<()> {
    if !matches!(url.scheme(), "http" | "https")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(BAD_SERVER);
    }
    secure(url)
}

// Browsers already decide this for themselves.
#[cfg(target_arch = "wasm32")]
fn secure(_: &Url) -> Result<()> {
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn secure(url: &Url) -> Result<()> {
    if url.scheme() == "https" || crate::trust::is_loopback(url) {
        Ok(())
    } else {
        Err(Error::Insecure)
    }
}

fn validate_relying_party(web: &Url, options: &str, register: bool) -> Result<()> {
    let value: Value = serde_json::from_str(options).map_err(|_| BAD_REPLY)?;
    let rp = if register {
        &value["rp"]["id"]
    } else {
        &value["rpId"]
    };
    if rp.as_str() != web.host_str() {
        return Err(Error::Invalid(
            "The passkey belongs to a different server. Check the Bubsie server address.",
        ));
    }
    Ok(())
}

fn parse<T: DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|_| BAD_REPLY)
}

pub(crate) fn event(mut value: Value) -> Result<Event> {
    let metadata = value["metadata"].as_str().ok_or(BAD_REPLY)?;
    value["metadata"] = serde_json::from_str(metadata).map_err(|_| BAD_REPLY)?;
    parse(value)
}

fn events(value: Value) -> Result<Vec<Event>> {
    let items: Vec<Value> = parse(value)?;
    items.into_iter().map(event).collect()
}

pub(crate) fn decode(status: u16, mut envelope: Value) -> Result<Value> {
    if status >= 500 || status == 429 {
        return Err(Error::Unavailable);
    }
    let error = &envelope["errors"][0];
    let code = error["extensions"]["code"].as_str();
    if status == 401 || code == Some("UNAUTHENTICATED") {
        return Err(Error::Unauthorized);
    }
    let message = || {
        error["message"]
            .as_str()
            .unwrap_or("Check your entry and try again.")
            .to_owned()
    };
    if message().starts_with("SYNC_") {
        return Err(Error::Refused(message()));
    }
    match code {
        Some("REFUSED") => return Err(Error::Refused(message())),
        // GraphQL servers use this code for operations missing from their
        // schema, never for rejected variable values.
        Some("GRAPHQL_VALIDATION_FAILED") => return Err(Error::ServerOutdated),
        Some("GRAPHQL_PARSE_FAILED" | "BAD_USER_INPUT" | "CODE_TAKEN") => {
            return Err(Error::Validation(message()));
        }
        _ => {}
    }
    if !(200..300).contains(&status) || !error.is_null() {
        return Err(Error::Unavailable);
    }
    if !envelope["data"].is_object() {
        return Err(BAD_REPLY);
    }
    Ok(envelope["data"].take())
}

#[cfg(not(target_arch = "wasm32"))]
fn http() -> ureq::config::Config {
    let config = Agent::config_builder()
        .timeout_global(Some(Duration::from_millis(REQUEST_MS.into())))
        .max_redirects(0)
        .http_status_as_error(false);
    #[cfg(target_vendor = "apple")]
    let config = config.tls_config(
        ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build(),
    );
    config.build()
}

// Offline phones and stopped servers are common. Only a server that answered
// can have a certificate problem worth a second connection.
#[cfg(not(target_arch = "wasm32"))]
fn answered(error: &ureq::Error) -> bool {
    use std::io::ErrorKind::{
        AddrNotAvailable, ConnectionRefused, HostUnreachable, NetworkDown, NetworkUnreachable,
        TimedOut, WouldBlock,
    };
    match error {
        ureq::Error::Timeout(_) | ureq::Error::HostNotFound => false,
        ureq::Error::Io(error) => !matches!(
            error.kind(),
            AddrNotAvailable
                | ConnectionRefused
                | HostUnreachable
                | NetworkDown
                | NetworkUnreachable
                | TimedOut
                | WouldBlock
        ),
        _ => true,
    }
}

pub struct Api {
    #[cfg(not(target_arch = "wasm32"))]
    agent: std::cell::RefCell<Agent>,
    #[cfg(not(target_arch = "wasm32"))]
    trusted: std::cell::RefCell<crate::trust::Trusted>,
    #[cfg(not(target_arch = "wasm32"))]
    pub clock_offset: std::cell::Cell<Option<i64>>,
    web: Url,
    server: Option<Server>,
    session: Option<Session>,
    vault: Vault,
}

impl Api {
    pub fn new(vault: Vault) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let trusted = vault.trusted_servers();
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            agent: trusted.agent(http()).into(),
            #[cfg(not(target_arch = "wasm32"))]
            trusted: trusted.into(),
            #[cfg(not(target_arch = "wasm32"))]
            clock_offset: Default::default(),
            web: default_web(),
            server: None,
            session: None,
            vault,
        }
    }

    // Use an independent, signed-out client so a slow suggestion never
    // delays an explicit sign-in or receives an existing session.
    #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
    pub async fn autofill(web: Url) -> Option<String> {
        let mut api = Self::new(Vault::system()?);
        api.web = web;
        let request = Request::StartPasskey {
            register: false,
            email: None,
        };
        let Reply::Passkey(options) = api.run(&request).await.ok()? else {
            return None;
        };
        Some(options)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn unreachable(&self, url: &Url, error: &ureq::Error) -> Error {
        if !answered(error) {
            return Error::Unavailable;
        }
        let mut trusted = self.trusted.borrow_mut();
        let found = trusted.explain(url, &http().new_agent(), Duration::from_secs(5));
        // A server that now has a public certificate lost its exception.
        self.agent.replace(trusted.agent(http()));
        found.map_or(Error::Unavailable, Error::Untrusted)
    }

    async fn discover(&self, web: &Url) -> Result<Server> {
        secure(web)?;
        let url = web.join("/.well-known/config").map_err(|_| BAD_SERVER)?;
        #[cfg(target_arch = "wasm32")]
        let config = crate::browser::fetch(&url, None, None, false).await?;
        #[cfg(not(target_arch = "wasm32"))]
        let config: Value = {
            let reply = self.agent.borrow().get(url.as_str()).call();
            let mut reply = reply.map_err(|error| self.unreachable(&url, &error))?;
            if !reply.status().is_success() {
                return Err(BAD_SERVER);
            }
            reply.body_mut().read_json().map_err(|_| BAD_SERVER)?
        };
        let api: Url = parse(config["apiUrl"].clone()).map_err(|_| BAD_SERVER)?;
        validate_address(&api)?;
        if web.scheme() == "https" && api.scheme() != "https" {
            return Err(BAD_SERVER);
        }
        Ok(Server {
            web: web.clone(),
            api,
        })
    }

    async fn server(&mut self) -> Result<Server> {
        if let Some(server) = &self.server {
            return Ok(server.clone());
        }
        let server = self.discover(&self.web).await?;
        self.server = Some(server.clone());
        Ok(server)
    }

    #[cfg(target_arch = "wasm32")]
    async fn post(
        &self,
        api: &Url,
        token: Option<&str>,
        query: &str,
        variables: &Value,
    ) -> Result<Value> {
        crate::browser::fetch(
            api,
            token,
            Some(json!({"query":query, "variables":variables})),
            query == CHANGES,
        )
        .await
    }

    #[cfg(not(target_arch = "wasm32"))]
    async fn post(
        &self,
        api: &Url,
        token: Option<&str>,
        query: &str,
        variables: &Value,
    ) -> Result<Value> {
        secure(api)?;
        let mut request = self.agent.borrow().post(api.as_str());
        if query == CHANGES {
            request = request
                .config()
                .timeout_global(Some(Duration::from_millis(WATCH_MS.into())))
                .build();
        }
        if let Some(token) = token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        let sent = chrono::Utc::now();
        let mut response = request
            .send_json(json!({"query":query, "variables":variables}))
            .map_err(|error| self.unreachable(api, &error))?;
        let elapsed = (chrono::Utc::now() - sent).num_milliseconds();
        if token.is_some()
            && response.status().is_success()
            && (0..5000).contains(&elapsed)
            && let Some(date) = response.headers().get("date").and_then(|v| v.to_str().ok())
            && let Ok(server) = chrono::DateTime::parse_from_rfc2822(date)
        {
            let skew = server.timestamp_millis() + 500 - sent.timestamp_millis() - elapsed / 2;
            self.clock_offset
                .set(Some(if skew.abs() < 2000 { 0 } else { skew }));
        }
        let status = response.status().as_u16();
        if status == 401 {
            return Err(Error::Unauthorized);
        }
        let envelope = response
            .body_mut()
            .read_json()
            .map_err(|_| Error::Unavailable)?;
        decode(status, envelope)
    }

    async fn public(&mut self, query: &str, vars: Value) -> Result<Value> {
        let api = self.server().await?.api;
        self.post(&api, None, query, &vars).await
    }

    fn current_session(&self, previous: &Session) -> Result<Session> {
        self.vault
            .read_session()
            .map_err(Error::Invalid)?
            .filter(|s| s.id == previous.id && s.owner() == previous.owner())
            .ok_or(Error::Expired)
    }

    pub async fn observe(&self, owner: &Owner, request: Observe) -> Result<Observation> {
        let session = self
            .vault
            .read_session()
            .map_err(Error::Invalid)?
            .filter(|s| s.owner() == *owner)
            .ok_or(Error::Expired)?;
        let result = match request {
            Observe::Wait(after) => {
                let mut data = self
                    .send(&session, CHANGES, &json!({"after":after}))
                    .await?;
                let revision = data.get_mut("householdChanges").ok_or(BAD_REPLY)?.take();
                Observation::Revision(parse(revision)?)
            }
            Observe::Read(selected) => {
                let profile: Profile = parse(self.send(&session, PROFILE, &json!({})).await?)?;
                if profile.me.id != owner.user {
                    return Err(Error::Expired);
                }
                let mut ids: Vec<_> = profile.my_babies.iter().map(|b| b.id).collect();
                ids.sort_by_key(|id| Some(*id) != selected);
                let mut recent = Vec::new();
                for id in ids {
                    let current = self.current_session(&session)?;
                    let mut data = self
                        .send(&current, SHARED_RECENT, &recent_variables(id))
                        .await?;
                    let rows = events(data["recentEvents"].take())?;
                    if rows.iter().any(|row| row.baby_id != id) {
                        return Err(BAD_REPLY);
                    }
                    recent.push((id, rows));
                }
                Observation::Snapshot(profile, recent)
            }
        };
        self.current_session(&session)?;
        Ok(result)
    }

    async fn send(&self, session: &Session, query: &str, vars: &Value) -> Result<Value> {
        let reply = self
            .post(
                &session.server.api,
                Some(&session.tokens.token),
                query,
                vars,
            )
            .await;
        #[cfg(target_arch = "wasm32")]
        self.current_session(session)?;
        reply
    }

    async fn authorized(&mut self, query: &str, vars: Value) -> Result<Value> {
        let session = self.session.as_ref().ok_or(Error::Expired)?;
        #[cfg(target_arch = "wasm32")]
        let session = &self.current_session(session)?;
        let result = self.send(session, query, &vars).await;
        if result != Err(Error::Unauthorized) {
            return result;
        }
        let next = self.rotate(session).await?;
        self.session = Some(next.clone());
        self.send(&next, query, &vars).await
    }

    async fn compatible(&mut self, query: &str, vars: Value) -> Result<Value> {
        let fallback = match query {
            SHARED_RECENT => RECENT,
            SHARED_RANGE => RANGE,
            SHARED_CREATE => CREATE,
            SHARED_EDIT if vars.get("paused").is_none() => EDIT,
            _ => return self.authorized(query, vars).await,
        };
        match self.authorized(query, vars.clone()).await {
            Err(Error::ServerOutdated) => self.authorized(fallback, vars).await,
            result => result,
        }
    }

    async fn rotate(&self, session: &Session) -> Result<Session> {
        #[cfg(target_arch = "wasm32")]
        let _lock = crate::browser::SessionLock::acquire().await?;
        #[cfg(target_arch = "wasm32")]
        if let Some(newer) = self.rotated_elsewhere(session)? {
            return Ok(newer);
        }
        let refreshed = self
            .post(
                &session.server.api,
                None,
                REFRESH,
                &json!({"refresh":session.tokens.refresh_token}),
            )
            .await;
        #[cfg(target_arch = "wasm32")]
        if let Some(newer) = self.rotated_elsewhere(session)? {
            return Ok(newer);
        }
        let tokens: Tokens = match refreshed {
            Ok(mut data) => parse(data["refreshToken"].take())?,
            Err(Error::Refused(_)) => {
                self.vault.clear_session().map_err(Error::Invalid)?;
                return Err(Error::Expired);
            }
            Err(Error::ServerOutdated | Error::Validation(_)) => return Err(Error::Unavailable),
            Err(error) => return Err(error),
        };
        if tokens.user.id != session.tokens.user.id {
            return Err(BAD_REPLY);
        }
        let next = Session {
            id: session.id,
            server: session.server.clone(),
            tokens,
        };
        self.vault.save_session(&next).map_err(Error::Invalid)?;
        Ok(next)
    }

    #[cfg(target_arch = "wasm32")]
    fn rotated_elsewhere(&self, session: &Session) -> Result<Option<Session>> {
        let current = self.current_session(session)?;
        Ok((current.tokens.token != session.tokens.token
            || current.tokens.refresh_token != session.tokens.refresh_token)
            .then_some(current))
    }

    async fn sign_in(&mut self, tokens: Tokens) -> Result<Reply> {
        let session = Session {
            id: Id::new_v4(),
            server: self.server().await?,
            tokens,
        };
        #[cfg(target_arch = "wasm32")]
        let _lock = crate::browser::SessionLock::acquire().await?;
        #[cfg(target_arch = "wasm32")]
        {
            if self.vault.read_session().map_err(Error::Invalid)?.is_some() {
                return Err(Error::Expired);
            }
            self.vault.select_queue(&session.owner()).await?;
        }
        let mut local = self.read_local()?;
        self.vault.save_session(&session).map_err(Error::Invalid)?;
        #[cfg(not(target_arch = "wasm32"))]
        self.vault.remember_email(None);
        local.select(session.owner());
        self.session = Some(session.clone());
        Ok(Reply::SignedIn(session.owner(), Box::new(local)))
    }

    fn read_local(&self) -> Result<Local> {
        self.vault.read().map_err(|_| {
            Error::Invalid(
                "Couldn’t read the saved logs on this device. Your data hasn’t been replaced.",
            )
        })
    }

    fn restore(&mut self) -> Result<Reply> {
        let mut local = self.read_local()?;
        if let Some(session) = self.vault.read_session().map_err(Error::Invalid)? {
            self.web = session.server.web.clone();
            self.server = Some(session.server.clone());
            let owner = session.owner();
            local.select(owner.clone());
            self.session = Some(session);
            Ok(Reply::SignedIn(owner, Box::new(local)))
        } else {
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(web) = local.web {
                self.web = web;
            }
            self.server = None;
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(mail) = self.vault.pending_email(&self.web) {
                return Ok(Reply::SignInEmail(mail));
            }
            Ok(Reply::SignedOut(self.web.clone()))
        }
    }

    /// Take over the sign-in and settings of the web app that Rune replaced.
    /// They stay in place until the new session is saved.
    #[cfg(target_arch = "wasm32")]
    async fn continue_previous_web(&mut self) -> Result<Option<Reply>> {
        use crate::browser::{SessionLock, previous_web, retire_previous_web};
        if previous_web()?.is_none() {
            return Ok(None);
        }
        // An open tab of the old app rotates the same refresh token.
        let _lock = SessionLock::previous_web().await?;
        let Some(previous) = previous_web()? else {
            return Ok(None);
        };
        if self.vault.read_session().map_err(Error::Invalid)?.is_some() {
            retire_previous_web();
            return Ok(None);
        }
        let vars = json!({"refresh": previous.refresh_token});
        let tokens = match self.public(REFRESH, vars).await {
            Ok(mut data) => parse(data["refreshToken"].take())?,
            Err(Error::Refused(_)) => {
                retire_previous_web();
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        let mut reply = self.sign_in(tokens).await?;
        if let Reply::SignedIn(_, local) = &mut reply {
            previous.apply(&mut local.journal);
        }
        retire_previous_web();
        Ok(Some(reply))
    }

    async fn device_poll(&mut self, code: &str) -> Result<Reply> {
        let vars = json!({"code":code});
        let mut data = self.public(POLL, vars).await?;
        let poll = &mut data["pollDeviceCode"];
        match poll["status"].as_str() {
            Some("pending") => Ok(Reply::Pending),
            // The user can leave the pairing screen while this request is
            // in flight. The controller checks the active code before saving.
            Some("approved") => Ok(Reply::Approved(parse(poll.take())?)),
            Some("expired") => Err(BAD_CODE),
            Some("redirected") => {
                let destination = origin(poll["webUrl"].as_str().ok_or(BAD_SERVER)?)?;
                if destination == self.web {
                    return Err(BAD_CODE);
                }
                Ok(Reply::Redirected(destination))
            }
            _ => Err(BAD_REPLY),
        }
    }

    async fn register_station(&self, code: &str, server: &Server) -> Result<DeviceCode> {
        let mut data = self
            .post(&server.api, None, DEVICE, &json!({"code":code}))
            .await?;
        let link: DeviceCode = parse(data["requestDeviceCode"].take())?;
        if link.code != code {
            return Err(BAD_CODE);
        }
        Ok(link)
    }

    pub async fn run(&mut self, request: &Request) -> Result<Reply> {
        let result = self.handle(request).await;
        if matches!(result, Err(Error::Expired)) {
            self.session = None;
        }
        result
    }

    async fn account_deletion(&mut self, code: Option<&str>) -> Result<Reply> {
        let session = self.session.as_ref().ok_or(Error::Expired)?;
        let owner = session.owner();
        let email = &session.tokens.user.email;
        let (query, variables) = match code {
            None => (SEND_DELETION_CODE, json!({"email": email})),
            Some(code) => (DELETE_ACCOUNT, json!({"email": email, "code": code})),
        };
        let response = if cfg!(target_arch = "wasm32") && code.is_some() {
            let current = self.current_session(session)?;
            self.post(
                &current.server.api,
                Some(&current.tokens.token),
                query,
                &variables,
            )
            .await
        } else {
            self.authorized(query, variables).await
        };
        let data = match response {
            Err(Error::ServerOutdated) => {
                return Err(Error::Invalid(
                    "This server doesn’t support account deletion yet. Ask the server operator to update Bubsie.",
                ));
            }
            other => other?,
        };
        if code.is_none() {
            return if data["requestAccountDeletion"] == true {
                Ok(Reply::Ok)
            } else {
                Err(BAD_REPLY)
            };
        }
        if data["deleteAccount"] != json!(owner.user) {
            return Err(BAD_REPLY);
        }
        // The server has committed. Local cleanup problems must never look
        // like a failed deletion or prompt a second destructive request.
        self.session = None;
        let cleanup_failed = self.vault.forget_deleted(&owner).is_err();
        Ok(Reply::AccountDeleted { cleanup_failed })
    }

    async fn handle(&mut self, request: &Request) -> Result<Reply> {
        use Request::*;
        match request {
            Restore => {
                #[cfg(target_arch = "wasm32")]
                {
                    self.vault.prepare().await?;
                    if let Some(reply) = self.continue_previous_web().await? {
                        return Ok(reply);
                    }
                }
                self.restore()
            }
            SaveServer(web) => {
                if self.session.is_some() {
                    return Err(Error::Invalid("Sign out before changing servers."));
                }
                let failed = Error::Invalid(
                    "Couldn’t save the server on this device. Check your storage and try again.",
                );
                #[cfg(not(target_arch = "wasm32"))]
                {
                    // Save independently of connectivity. The next operation
                    // discovers this server's API before sending any sign-in data.
                    let mut local = self.read_local()?;
                    local.web = Some(web.clone());
                    self.vault.save(&local).map_err(|_| failed)?;
                    if self.web != *web {
                        self.vault.remember_email(None);
                    }
                    self.server = None;
                    self.web = web.clone();
                }
                #[cfg(target_arch = "wasm32")]
                crate::browser::save_login_server(&web.origin().ascii_serialization())
                    .map_err(|_| failed)?;
                Ok(Reply::ServerSaved(web.clone()))
            }
            #[cfg(target_arch = "wasm32")]
            TrustServer(_) => Err(BAD_SERVER),
            #[cfg(not(target_arch = "wasm32"))]
            TrustServer(server) => {
                let mut trusted = self.trusted.borrow_mut();
                trusted.add(server).map_err(|_| {
                    Error::Invalid(
                        "Couldn’t save this on your device. Check your storage and try again.",
                    )
                })?;
                self.agent.replace(trusted.agent(http()));
                Ok(Reply::ServerTrusted)
            }
            SendLink(email) => {
                let sent_at = chrono::Utc::now();
                let variables = json!({"email":email, "native":!cfg!(target_arch = "wasm32")});
                let request_id = match self.public(REQUEST_EMAIL, variables).await {
                    Ok(mut data) => Some(parse(data["requestEmailSignIn"].take())?),
                    // Only retry a schema rejection. A timeout may have delivered the email.
                    Err(Error::ServerOutdated) => {
                        let result = self.public(SEND_LINK, json!({"email":email})).await?;
                        if result["requestMagicLink"] != true {
                            return Err(BAD_REPLY);
                        }
                        None
                    }
                    Err(error) => return Err(error),
                };
                let mail = SignInEmail {
                    web: self.web.clone(),
                    email: email.clone(),
                    request_id,
                    sent_at,
                };
                #[cfg(not(target_arch = "wasm32"))]
                self.vault.remember_email(Some(&mail));
                Ok(Reply::SignInEmail(mail))
            }
            Demo { email, password } => {
                if !is_demo(&self.web) {
                    return Err(BAD_SERVER);
                }
                let mut data = self
                    .public(DEMO, json!({"email":email,"password":password}))
                    .await?;
                self.sign_in(parse(data["demoSignIn"].take())?).await
            }
            VerifyCode { request_id, code } => {
                let mut data = self
                    .public(VERIFY_CODE, json!({"requestId":request_id,"code":code}))
                    .await?;
                if data["verifySignInCode"].is_null() {
                    return Err(Error::Invalid(
                        "That code didn’t work. Check the latest email or request a new code.",
                    ));
                }
                self.sign_in(parse(data["verifySignInCode"].take())?).await
            }
            Verify(token) => {
                let mut data = self.public(VERIFY, json!({"token":token})).await?;
                if data["verifyMagicLink"].is_null() {
                    return Err(Error::Invalid(
                        "This sign-in link has expired or was already used. Request a new link.",
                    ));
                }
                self.sign_in(parse(data["verifyMagicLink"].take())?).await
            }
            StartPasskey { register, email } => {
                let options = if *register {
                    self.authorized(REGISTER, json!({})).await?["passkeyRegisterStart"]["optionsJSON"].take()
                } else {
                    self.public(PASSKEY, json!({"email":email})).await?["passkeyAuthStart"]["optionsJSON"].take()
                };
                let options: String = parse(options)?;
                validate_relying_party(&self.web, &options, *register)?;
                Ok(Reply::Passkey(options))
            }
            FinishPasskey {
                register,
                response,
                nickname,
            } => {
                if *register {
                    let data = self
                        .authorized(ENROLL, json!({"response":response,"nickname":nickname}))
                        .await?;
                    if data["passkeyRegisterFinish"].is_null() {
                        return Err(Error::Invalid("Couldn’t register the passkey."));
                    }
                    Ok(Reply::Ok)
                } else {
                    let mut data = self
                        .public(AUTHENTICATE, json!({"response":response}))
                        .await?;
                    if data["passkeyAuthFinish"].is_null() {
                        return Err(Error::Invalid("Couldn’t verify the passkey."));
                    }
                    self.sign_in(parse(data["passkeyAuthFinish"].take())?).await
                }
            }
            Passkeys => Ok(Reply::Passkeys(parse(
                self.authorized(PASSKEYS, json!({})).await?["myPasskeys"].take(),
            )?)),
            Revoke(id) => {
                if self.authorized(REVOKE, json!({"id":id})).await?["passkeyRevoke"] != true {
                    return Err(Error::Invalid("Couldn’t remove the passkey."));
                }
                Ok(Reply::Ok)
            }
            Device => {
                let link =
                    parse(self.public(DEVICE, json!({})).await?["requestDeviceCode"].take())?;
                Ok(Reply::Device(link, self.web.clone()))
            }
            #[cfg(target_arch = "wasm32")]
            RegisterStation { code, from } => {
                let server = self.server().await?;
                let link = self.register_station(code, &server).await?;
                crate::browser::confirm_transfer(from.as_str(), code).await;
                Ok(Reply::Device(link, self.web.clone()))
            }
            #[cfg(not(target_arch = "wasm32"))]
            MoveStation { code, to } => {
                if self.session.is_some() || to == &self.web {
                    return Err(BAD_CODE);
                }
                let target = self.discover(to).await?;
                let link = self.register_station(code, &target).await?;
                if self.public(CONFIRM, json!({"code":code})).await?["confirmDeviceCodeRedirect"]
                    != true
                {
                    return Err(BAD_CODE);
                }
                self.server = Some(target);
                self.web = to.clone();
                Ok(Reply::Device(link, to.clone()))
            }
            Poll(code) => self.device_poll(code).await,
            FinishPairing(tokens) => self.sign_in(tokens.clone()).await,
            Approve(code) => {
                if self.authorized(APPROVE, json!({"code":code})).await?["approveDeviceCode"]
                    != true
                {
                    return Err(BAD_CODE);
                }
                Ok(Reply::Ok)
            }
            Redirect { code, web } => {
                // Only the station can check an HTTP address from an HTTPS page.
                let mixed_content = cfg!(target_arch = "wasm32")
                    && self.web.scheme() == "https"
                    && web.scheme() == "http";
                if !mixed_content {
                    self.discover(web).await?;
                }
                if self
                    .public(REDIRECT, json!({"code":code,"web":web}))
                    .await?["redirectDeviceCode"]
                    != true
                {
                    return Err(BAD_CODE);
                }
                Ok(Reply::Ok)
            }
            CheckRedirect(code) => {
                let data = self.public(REDIRECT_STATE, json!({"code":code})).await?;
                let target = &data["deviceCodeRedirect"];
                if target.is_null() {
                    return Err(BAD_CODE);
                }
                if target["confirmed"] == true {
                    Ok(Reply::Redirected(origin(
                        target["webUrl"].as_str().ok_or(BAD_SERVER)?,
                    )?))
                } else {
                    Ok(Reply::Pending)
                }
            }
            Profile => Ok(Reply::Profile(parse(
                self.authorized(PROFILE, json!({})).await?,
            )?)),
            CreateHousehold => {
                self.authorized("mutation { createHousehold { id } }", json!({}))
                    .await?;
                Ok(Reply::Ok)
            }
            Join(code) => {
                self.authorized(JOIN, json!({"code":code})).await?;
                Ok(Reply::Ok)
            }
            Invite(email) => {
                let result = self.authorized(INVITE, json!({"email":email})).await?;
                if result["invitePartner"] != true {
                    return Err(BAD_REPLY);
                }
                Ok(Reply::Ok)
            }
            Archive(id, name, confirmed) => {
                let result = self.authorized("mutation($id:String!,$name:String!,$archived:Boolean!,$confirmed:String){setBabyArchived(id:$id,name:$name,archived:$archived,confirmedName:$confirmed)}",json!({"id":id,"name":name,"archived":confirmed.is_some(),"confirmed":confirmed})).await?;
                if result["setBabyArchived"] != true {
                    return Err(BAD_REPLY);
                }
                Ok(Reply::Ok)
            }
            SaveBaby { id, fields } => {
                let (query, key) = if id.is_some() {
                    (EDIT_BABY, "updateBaby")
                } else {
                    (ADD_BABY, "addBaby")
                };
                Ok(Reply::Baby(parse(
                    self.authorized(query, fields.clone()).await?[key].take(),
                )?))
            }
            Recent(id) => Ok(Reply::Events(events(
                self.compatible(SHARED_RECENT, recent_variables(*id))
                    .await?["recentEvents"]
                    .take(),
            )?)),
            #[cfg(any(test, all(target_os = "android", feature = "android-voice")))]
            VoiceHistory {
                baby,
                user,
                household,
                source,
                ..
            } => {
                use crate::assistant::history::Source;
                let (query, vars) = match source {
                    Source::Latest(kind, limit) => (
                        VOICE_LATEST,
                        json!({"baby":baby, "type":kind.key(), "limit":limit}),
                    ),
                    Source::Period(start, end) => {
                        (VOICE_PERIOD, json!({"baby":baby, "start":start, "end":end}))
                    }
                };
                let mut data = self.authorized(query, vars).await?;
                if data["me"]["id"] != json!(user)
                    || data["myHousehold"]["id"] != json!(household)
                    || !data["myBabies"]
                        .as_array()
                        .is_some_and(|list| list.iter().any(|b| b["id"] == json!(baby)))
                {
                    return Err(Error::Unauthorized);
                }
                Ok(Reply::Events(events(data["matches"].take())?))
            }
            Range { baby, start, end } => Ok(Reply::Events(events(
                self.compatible(SHARED_RANGE, json!({"babyId":baby,"start":start,"end":end}))
                    .await?["eventsOverlappingRange"]
                    .take(),
            )?)),
            Write(pending, sent_at) => {
                let (query, key) = match pending.change {
                    Change::Create(_) => (SHARED_CREATE, "logEvent"),
                    Change::Edit { .. } => (SHARED_EDIT, "updateEvent"),
                    Change::Delete(_) => (DELETE, "deleteEvent"),
                };
                let mut variables = pending.change.sync_variables(*sent_at);
                if !pending.unversioned {
                    variables["operationId"] = json!(pending.id);
                }
                if !pending.unversioned && !matches!(pending.change, Change::Create(_)) {
                    let version = pending.base.ok_or_else(|| {
                        Error::Refused(
                            "SYNC_CONFLICT This older entry has no saved version.".into(),
                        )
                    })?;
                    variables["expectedVersion"] = json!(version);
                    variables["predecessorId"] = json!(pending.predecessor);
                }
                let mut local_pause = false;
                let mut value = if cfg!(any(
                    test,
                    all(target_os = "android", feature = "android-voice")
                )) && query == SHARED_EDIT
                    && !pending.unversioned
                    && variables["paused"].is_boolean()
                {
                    match self.authorized(query, variables.clone()).await {
                        Err(Error::ServerOutdated) => {
                            // Keep the exact operation, predecessor, revision and end time.
                            // API 0.6.0 consumes a revision even for an empty resume edit.
                            local_pause = variables["paused"] == true;
                            variables.as_object_mut().ok_or(BAD_REPLY)?.remove("paused");
                            self.authorized(EDIT, variables).await?
                        }
                        result => result?,
                    }
                } else {
                    self.compatible(query, variables).await?
                };
                let value = value[key].take();
                if key == "deleteEvent" {
                    if value != true {
                        return Err(BAD_REPLY);
                    }
                    return Ok(Reply::Written(None));
                }
                let superseded = value["superseded"] == true;
                let saved = event(value)?;
                let sent = pending.change.event();
                if saved.id != sent.id || (saved.baby_id != sent.baby_id && !pending.unversioned) {
                    return Err(BAD_REPLY);
                }
                if superseded {
                    return Ok(Reply::Superseded);
                }
                if local_pause {
                    return Ok(Reply::LocalPause(saved));
                }
                Ok(Reply::Written(Some(saved)))
            }
            Growth(id) => Ok(Reply::Growth(parse(
                self.authorized(GROWTH, json!({"babyId":id})).await?["measurements"].take(),
            )?)),
            SaveMeasurement { id, fields } => {
                let (query, key) = if id.is_some() {
                    (EDIT_MEASUREMENT, "updateMeasurement")
                } else {
                    (MEASURE, "addMeasurement")
                };
                Ok(Reply::Measurement(parse(
                    self.authorized(query, fields.clone()).await?[key].take(),
                )?))
            }
            DeleteMeasurement(id) => {
                if self
                    .authorized(DELETE_MEASUREMENT, json!({"id":id}))
                    .await?["deleteMeasurement"]
                    != true
                {
                    return Err(BAD_REPLY);
                }
                Ok(Reply::Ok)
            }
            SendDeletionCode => self.account_deletion(None).await,
            DeleteAccount(code) => {
                #[cfg(target_arch = "wasm32")]
                let _lock = crate::browser::SessionLock::deletion().await?;
                self.account_deletion(Some(code)).await
            }
            #[cfg(any(test, target_os = "android", target_os = "ios"))]
            TimerDelivery(owner) => {
                if self.session.as_ref().is_none_or(|s| s.owner() != **owner) {
                    return Err(Error::Invalid("Timer account changed"));
                }
                // Older APIs support ntfy without advertising a Firebase project.
                const QUERY: &str = "query TimerDelivery { timerDelivery { apple ntfy fcm { apiKey appId projectId relay } } }";
                let settings = match self.authorized(QUERY, json!({})).await {
                    Ok(data) => parse(data["timerDelivery"].clone())?,
                    Err(Error::ServerOutdated) => crate::api::TimerDelivery {
                        apple: None,
                        ntfy: true,
                        fcm: None,
                    },
                    Err(error) => return Err(error),
                };
                Ok(Reply::TimerDelivery(settings))
            }
            #[cfg(any(test, target_os = "android", target_os = "ios"))]
            TimerPush(owner, registration) => {
                let session = self
                    .session
                    .as_ref()
                    .filter(|s| s.owner() == **owner)
                    .ok_or(Error::Invalid("Timer account changed"))?;
                let mut vars = registration.clone();
                vars["installation"] = json!(session.id);
                let mutation = if vars["apple"].is_string() {
                    SET_APPLE_PUSH
                } else if vars["fid"].is_string() {
                    SET_FCM_PUSH
                } else {
                    SET_TIMER_PUSH
                };
                let response = self.authorized(mutation, vars).await?;
                if response["setTimerPush"] != true {
                    return Err(BAD_REPLY);
                }
                Ok(Reply::Ok)
            }
            SignOut => {
                #[cfg(any(target_os = "android", target_os = "ios"))]
                if let Some(session) = self.session.clone() {
                    // Sign-out remains local and immediate if the server is offline.
                    let api = Self::new(self.vault.clone());
                    let _ = std::thread::Builder::new().spawn(move || {
                        let _ = pollster::block_on(api.send(
                            &session,
                            SET_TIMER_PUSH,
                            &json!({"installation":session.id}),
                        ));
                    });
                }
                #[cfg(target_arch = "wasm32")]
                let _lock = crate::browser::SessionLock::acquire().await?;
                #[cfg(target_arch = "wasm32")]
                self.current_session(self.session.as_ref().ok_or(Error::Expired)?)?;
                self.vault.clear_session().map_err(Error::Invalid)?;
                self.session = None;
                Ok(Reply::SignedOut(self.web.clone()))
            }
        }
    }
}

#[cfg(any(test, target_os = "android", target_os = "ios"))]
const SET_APPLE_PUSH: &str = "mutation($installation:String!,$household:String!,$topic:String!,$apple:String!){setTimerPush(installation:$installation,household:$household,topic:$topic,apple:$apple)}";
#[cfg(any(test, target_os = "android", target_os = "ios"))]
const SET_FCM_PUSH: &str = "mutation($installation:String!,$household:String!,$topic:String!,$appId:String!,$fid:String!){setTimerPush(installation:$installation,household:$household,topic:$topic,appId:$appId,fid:$fid)}";

#[cfg(any(test, target_os = "android", target_os = "ios"))]
const SET_TIMER_PUSH: &str = "mutation($installation:String!,$household:String,$topic:String,$publicKey:String,$auth:String){setTimerPush(installation:$installation,household:$household,topic:$topic,publicKey:$publicKey,auth:$auth)}";

include!("operations.rs");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_recent_code_request_for_the_selected_server_can_be_reopened() {
        let temp = tempfile::tempdir().unwrap();
        let vault = Vault::isolated(temp.path().to_owned());
        let web = origin("https://family.example").unwrap();
        let other = origin("https://other.example").unwrap();
        let mut mail = SignInEmail {
            web: web.clone(),
            email: "caregiver@example.test".into(),
            request_id: Some(Id::new_v4()),
            sent_at: chrono::Utc::now(),
        };
        vault.remember_email(Some(&mail));
        assert!(vault.pending_email(&other).is_none());
        assert!(vault.pending_email(&web).is_none());
        vault.remember_email(Some(&mail));
        let mut app = Api::new(vault.clone());
        app.web = web.clone();
        assert!(matches!(app.restore(), Ok(Reply::SignInEmail(_))));
        pollster::block_on(app.run(&Request::SaveServer(other))).unwrap();
        assert!(vault.pending_email(&web).is_none());
        vault.remember_email(Some(&mail));
        vault.remember_email(None);
        assert!(vault.pending_email(&web).is_none());
        mail.sent_at -= chrono::TimeDelta::minutes(15);
        vault.remember_email(Some(&mail));
        assert!(vault.pending_email(&web).is_none());
        mail.sent_at = chrono::Utc::now();
        mail.request_id = None;
        vault.remember_email(Some(&mail));
        assert!(vault.pending_email(&web).is_none());
    }

    #[test]
    fn the_server_is_remembered_before_login_even_when_unreachable() {
        let temp = tempfile::tempdir().unwrap();
        let vault = Vault::isolated(temp.path().to_owned());
        let web = origin("http://127.0.0.1:1").unwrap();
        let mut app = Api::new(vault.clone());
        let selected = pollster::block_on(app.run(&Request::SaveServer(web.clone())));
        assert!(matches!(selected, Ok(Reply::ServerSaved(saved)) if saved == web));
        drop(app);
        let reopened = Api::new(Vault::isolated(temp.path().to_owned())).restore();
        assert!(matches!(reopened, Ok(Reply::SignedOut(saved)) if saved == web));
        assert!(vault.read_session().unwrap().is_none());
    }

    #[test]
    fn an_operation_the_server_does_not_know_is_not_a_rejected_entry() {
        let reply = |message: &str, code: &str| {
            decode(
                400,
                json!({"errors":[{"message":message,"extensions":{"code":code}}]}),
            )
        };
        for message in [
            "Unknown argument \"operationId\" on field \"Mutation.logEvent\".",
            "Cannot query field \"canManageBabies\" on type \"Query\".",
        ] {
            assert_eq!(
                reply(message, "GRAPHQL_VALIDATION_FAILED"),
                Err(Error::ServerOutdated)
            );
        }
        assert_eq!(
            reply("Enter a name.", "BAD_USER_INPUT"),
            Err(Error::Validation("Enter a name.".into()))
        );
    }

    #[test]
    fn only_an_explicit_refusal_can_expire_the_refresh_session() {
        let response =
            |code: &str| json!({"errors": [{"message":"Rejected", "extensions": {"code":code}}]});
        assert_eq!(
            decode(200, response("REFUSED")),
            Err(Error::Refused("Rejected".into()))
        );
        for code in ["GRAPHQL_VALIDATION_FAILED", "BAD_USER_INPUT", "CODE_TAKEN"] {
            assert!(!matches!(
                decode(400, response(code)),
                Err(Error::Refused(_))
            ));
        }
        assert_eq!(decode(400, Value::Null), Err(Error::Unavailable));
        assert_eq!(decode(503, response("REFUSED")), Err(Error::Unavailable));
        assert_eq!(decode(401, Value::Null), Err(Error::Unauthorized));
        assert_eq!(
            decode(200, response("UNAUTHENTICATED")),
            Err(Error::Unauthorized)
        );
    }
}
