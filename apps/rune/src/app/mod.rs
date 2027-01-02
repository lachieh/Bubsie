mod amounts;
mod care;
#[cfg(any(target_os = "android", target_os = "ios", test))]
mod controls;
mod delivery;
mod links;
mod live;
mod picker;
mod reminders;
#[cfg(any(
    test,
    target_os = "ios",
    all(target_os = "android", feature = "android-voice")
))]
mod shortcuts;
#[cfg(all(target_os = "android", feature = "android-voice"))]
pub(crate) use shortcuts::bridge::{bubsie_cancel, submit_android};
mod sync;

pub use amounts::{AmountDraft, Prompt};
pub use care::TimerAction;
pub use picker::Picker;

use std::collections::{HashMap, VecDeque};

use chrono::{Days, TimeDelta, Utc};
use rune::{TextEdit, Tx};
use url::Url;

use crate::{
    api::{DeviceCode, Request, origin},
    engine::Engine,
    forms::{Entry, Fields, device_code, invite_code},
    journal::Journal,
    model::{
        Baby, Day, Details, Event, Id, Instant, Kind, Measurement, Passkey, Side, local_day,
        midnight,
    },
    reports::{Metric, history_start, sunday},
    storage::{Owner, SignInEmail},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum History {
    #[default]
    List,
    Days,
    Week,
    Averages,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confirm {
    #[cfg(any(target_os = "android", test, feature = "scenes"))]
    PinPartnerTimers(Id),
    Resolve(Id),
    Account,
    Archive(Id),
    ArchiveName(Id),
    Passkey(Id),
    SignOut,
    Certificate,
}

/// A page below Settings. `ui::settings` draws the shared ones. The rest belong
/// to one OS and are drawn by its file in `ui::settings::os`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Account,
    Family,
    Preferences,
    Stations,
    About,
    TimerNotifications,
    Reminders,
    LiveActivities,
}

impl Setting {
    pub fn title(self) -> &'static str {
        match self {
            Self::Account => "Account",
            Self::Family => "Family",
            Self::Preferences => "Preferences",
            Self::Stations => "Stations",
            Self::About => "About Bubsie",
            Self::TimerNotifications => "Timer notifications",
            Self::Reminders => "Reminders",
            Self::LiveActivities => "Live Activities",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Loading,
    Login,
    Mail,
    PasteLink,
    AppLink,
    Device,
    Approve,
    Redirect,
    Family,
    Join,
    Setup,
    Baby(Option<Id>),
    Home,
    Pump,
    History,
    Calendar,
    Growth,
    Settings,
    Setting(Setting),
    Licenses,
    Privacy,
    DeleteAccount,
    DeletionCode,
    AccountDeleted,
    Passkeys,
    Station,
    StationSettings,
    Entry,
    Measurement(Option<Id>),
    Confirm(Confirm),
}

impl Page {
    pub fn tab(self) -> bool {
        matches!(self, Self::Home | Self::History | Self::Growth | Self::Pump)
    }

    /// These pages share one sheet, so opening one replaces the last.
    pub fn in_settings(self) -> bool {
        matches!(
            self,
            Self::Settings
                | Self::Setting(_)
                | Self::StationSettings
                | Self::Passkeys
                | Self::Licenses
        )
    }
}

/// A server certificate waiting for the caregiver's decision.
pub struct AskTrust {
    pub server: crate::api::Untrusted,
    /// What they were doing, to finish once they agree.
    pub(super) retry: Option<Request>,
}

#[cfg(any(test, feature = "scenes"))]
impl AskTrust {
    pub fn sample() -> Self {
        Self {
            server: crate::api::Untrusted {
                address: "bubsie.home.arpa:443".into(),
                fingerprint: (0..32_u8)
                    .map(|n| format!("{:02X}", n.wrapping_mul(37).wrapping_add(74)))
                    .collect::<Vec<_>>()
                    .join(":"),
                changed: false,
            },
            retry: None,
        }
    }
}

pub struct Period {
    pub baby: Id,
    pub from: Instant,
    pub to: Instant,
    pub events: Vec<Event>,
}

#[derive(Clone, Copy)]
pub enum Undo {
    Logged(Id),
    Removed(Id),
}

#[derive(Clone)]
pub enum Transfer {
    Leave {
        to: Url,
        code: String,
    },
    #[cfg(target_arch = "wasm32")]
    Arrive {
        from: Url,
        code: String,
    },
}

#[cfg(not(target_arch = "wasm32"))]
impl Transfer {
    pub fn accept(self, state: &mut State, _: &mut Tx) {
        let Self::Leave { to, code } = self;
        state.submit(Request::MoveStation { to, code });
    }
}

pub struct Toast {
    pub text: String,
    pub until: Instant,
    pub undo: Option<Undo>,
}

#[cfg(any(test, target_os = "ios", target_os = "android"))]
// Missing server timers in a restored journal are not evidence that they ended.
#[derive(PartialEq, Eq)]
enum TimerGap {
    Unconfirmed,
    Denied,
}

pub struct State {
    pub page: Page,
    pub history: History,
    pub week: Day,
    pub month: Day,
    pub selected_day: Option<Day>,
    pub average: Option<usize>,
    pub day: Option<Day>,
    pub mark: Option<Id>,
    pub metric: Metric,
    pub point: Option<usize>,
    pub side: Side,
    pub station_note: bool,
    pub now: Instant,
    pub journal: Journal,
    #[cfg(not(target_arch = "wasm32"))]
    suspended: Vec<crate::storage::Suspended>,
    pub fields: Fields,
    pub(crate) picker: Option<(i64, Picker)>,
    pub entry: Entry,
    pub delete_until: Option<Instant>,
    amounts: HashMap<Prompt, AmountDraft>,
    pub web: Url,
    pub advanced: bool,
    #[cfg(target_arch = "wasm32")]
    preferred_server: Option<Url>,
    pub owner: Option<Owner>,
    recovery_owner: Option<Owner>,
    pub pairing: Option<DeviceCode>,
    pub transfer: Option<Transfer>,
    pub passkeys: Option<Vec<Passkey>>,
    pub error: Option<String>,
    pub toast: Option<Toast>,
    pub status_space: Option<(Page, f32)>,
    pub pending_link: Option<String>,
    destination: Option<links::Destination>,
    #[cfg(target_arch = "wasm32")]
    published: Option<(links::Destination, usize)>,
    pub unsaved: bool,
    pub offline: bool,
    pub server_outdated: bool,
    pub credential: Option<bool>,
    pub os: crate::platform::Os,
    /// Whether the OS lets Bubsie show timers. `None` until it says, and always
    /// where it has nowhere to show them.
    pub timers_allowed: Option<bool>,
    pub live_updates_allowed: bool,
    pub apple_push_supported: bool,
    pub push_status: &'static str,
    pub delivery: Option<crate::api::TimerDelivery>,
    #[cfg(any(test, target_os = "android", target_os = "ios"))]
    delivery_prompted: bool,
    #[cfg(any(test, target_os = "ios", target_os = "android"))]
    delivery_revision: u32,
    pub reminders_allowed: Option<bool>,
    pub voice_off: bool,
    #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
    autofill: Option<crate::platform::Autofill>,
    last_link: Option<SignInEmail>,
    pub untrusted: Option<AskTrust>,
    declined_certificate: Option<String>,
    app_link_token: Option<Id>,
    deletion_resend_at: Option<Instant>,
    pub range: Option<Period>,
    cached_ranges: VecDeque<Period>,
    waiting_for_recent: Option<(Id, Instant)>,
    pub reading: bool,
    pub read_failed: bool,
    #[cfg(any(test, target_os = "ios", target_os = "android"))]
    timer_gaps: HashMap<Id, TimerGap>,
    #[cfg(any(test, target_os = "ios"))]
    home_seen: Option<(String, Instant)>,
    #[cfg(any(test, target_os = "ios"))]
    home_profile_verified: bool,
    pub growth_failed: std::collections::HashSet<Id>,
    pub redirect_deadline: Option<Instant>,
    variants: HashMap<Kind, Details>,
    /// The last timer finished here without an amount, and when.
    finished: Option<(Id, Instant)>,
    trail: Vec<Page>,
    join: Option<String>,
    approve: Option<String>,
    engine: Option<Engine>,
    startup_wake: Option<rune::Waker>,
    requests: VecDeque<Request>,
    current: Option<Request>,
    live: live::Live,
    read_superseded: bool,
    disconnected: bool,
    revision: u64,
    #[cfg(target_os = "android")]
    control_receipts: Vec<(String, bool)>,
    #[cfg(any(target_os = "android", test))]
    account_gone: bool,
    saving: bool,
    next_refresh: Instant,
    next_poll: Instant,

    hold_screen: bool,
    appearance: Option<rune::ColorScheme>,
}

impl Default for State {
    fn default() -> Self {
        let now = Utc::now();
        Self {
            page: Page::Loading,
            trail: vec![],
            history: History::List,
            week: sunday(local_day(now)),
            month: local_day(now),
            selected_day: None,
            average: None,
            day: None,
            mark: None,
            metric: Metric::Weight,
            point: None,
            side: Side::Both,
            station_note: false,
            now,
            journal: Journal::default(),
            #[cfg(not(target_arch = "wasm32"))]
            suspended: Vec::new(),
            fields: Fields::default(),
            picker: None,
            entry: Entry::default(),
            delete_until: None,
            amounts: HashMap::new(),
            web: crate::api::default_web(),
            advanced: false,
            #[cfg(target_arch = "wasm32")]
            preferred_server: crate::browser::preferred_server(),
            owner: None,
            recovery_owner: None,
            pairing: None,
            transfer: None,
            passkeys: None,
            error: None,
            toast: None,
            status_space: None,
            pending_link: None,
            destination: None,
            #[cfg(target_arch = "wasm32")]
            published: None,
            join: None,
            approve: None,
            unsaved: false,
            offline: false,
            server_outdated: false,
            credential: None,
            os: crate::platform::Os::CURRENT,
            timers_allowed: None,
            live_updates_allowed: false,
            apple_push_supported: false,
            push_status: "",
            delivery: None,
            #[cfg(any(test, target_os = "android", target_os = "ios"))]
            delivery_prompted: false,
            #[cfg(any(test, target_os = "ios", target_os = "android"))]
            delivery_revision: 0,
            reminders_allowed: None,
            voice_off: false,
            #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
            autofill: None,
            last_link: None,
            untrusted: None,
            declined_certificate: None,
            app_link_token: None,
            deletion_resend_at: None,
            range: None,
            cached_ranges: VecDeque::new(),
            waiting_for_recent: None,
            reading: false,
            read_failed: false,
            #[cfg(any(test, target_os = "ios", target_os = "android"))]
            timer_gaps: Default::default(),
            #[cfg(any(test, target_os = "ios"))]
            home_seen: None,
            #[cfg(any(test, target_os = "ios"))]
            home_profile_verified: false,
            growth_failed: Default::default(),
            redirect_deadline: None,
            variants: HashMap::new(),
            finished: None,
            engine: None,
            startup_wake: None,
            requests: VecDeque::new(),
            current: None,
            live: Default::default(),
            read_superseded: false,
            disconnected: false,
            revision: 0,
            #[cfg(target_os = "android")]
            control_receipts: vec![],
            #[cfg(any(target_os = "android", test))]
            account_gone: false,
            saving: false,
            next_refresh: now + TimeDelta::minutes(1),
            next_poll: now,
            hold_screen: false,
            appearance: None,
        }
    }
}

impl State {
    pub fn today(&self) -> Day {
        local_day(self.now)
    }

    pub fn baby(&self) -> Option<&Baby> {
        self.journal
            .profile
            .as_ref()?
            .my_babies
            .iter()
            .find(|b| Some(b.id) == self.journal.selected)
    }

    pub fn ready(&self) -> bool {
        self.waiting_for_recent.is_none() && self.has_recent()
    }

    pub fn has_recent(&self) -> bool {
        self.journal
            .selected
            .is_some_and(|baby| self.journal.recent.contains_key(&baby))
    }

    fn begin_recent(&mut self, baby: Id) {
        self.waiting_for_recent = Some((baby, self.now + TimeDelta::seconds(8)));
        self.enqueue(Request::Recent(baby));
    }

    fn finish_recent(&mut self, baby: Id) {
        if self.waiting_for_recent.is_some_and(|(id, _)| id == baby) {
            self.waiting_for_recent = None;
            self.journal.recent.entry(baby).or_default();
        }
    }

    fn reset_ranges(&mut self) {
        self.range = None;
        self.cached_ranges.clear();
        self.reading = false;
        self.read_failed = false;
        self.waiting_for_recent = None;
        self.requests
            .retain(|r| !matches!(r, Request::Range { .. }));
    }

    pub fn events(&self) -> Vec<Event> {
        let Some(baby) = self.journal.selected else {
            return vec![];
        };
        let snapshot = self
            .journal
            .recent
            .get(&baby)
            .map_or(&[][..], Vec::as_slice);
        self.journal.visible(baby, snapshot)
    }

    pub fn period_events(&self) -> Vec<Event> {
        let Some(period) = &self.range else {
            return vec![];
        };
        if self.journal.selected != Some(period.baby) {
            return vec![];
        }
        self.journal
            .visible(period.baby, &period.events)
            .into_iter()
            .filter(|e| e.overlaps(period.from, period.to, self.now))
            .collect()
    }

    pub fn event(&self, id: Id) -> Option<Event> {
        self.events()
            .into_iter()
            .find(|e| e.id == id)
            .or_else(|| self.period_events().into_iter().find(|e| e.id == id))
    }

    pub fn measurements(&self) -> &[Measurement] {
        self.journal
            .selected
            .and_then(|id| self.journal.growth.get(&id))
            .map_or(&[], Vec::as_slice)
    }

    pub fn open(&mut self, page: Page) {
        self.picker = None;
        self.delete_until = None;
        self.trail.push(self.page);
        self.page = page;
        self.error = None;
        #[cfg(any(test, target_os = "android", target_os = "ios"))]
        if matches!(
            page,
            Page::Setting(Setting::TimerNotifications | Setting::LiveActivities)
        ) {
            self.check_delivery();
        }
        if page == Page::Passkeys {
            self.enqueue(Request::Passkeys);
        }
        if page == Page::Redirect {
            self.fields.set("server", "https://");
        }
        if page == Page::Device {
            self.pairing = None;
            if self.transfer.is_some() {
                return;
            }
            self.enqueue(Request::Device);
        }
        if page == Page::Settings {
            self.enqueue(Request::Profile);
            for baby in self
                .journal
                .profile
                .as_ref()
                .map(|p| p.my_babies.clone())
                .unwrap_or_default()
            {
                self.enqueue(Request::Growth(baby.id));
            }
        }
    }

    pub fn trail(&self) -> &[Page] {
        &self.trail
    }

    pub fn can_go_back(&self) -> bool {
        !self.trail.is_empty()
    }

    pub fn back(&mut self) -> bool {
        if self.busy() {
            return true;
        }
        if self.page == Page::Confirm(Confirm::Certificate)
            && let Some(ask) = self.untrusted.take()
        {
            self.declined_certificate = Some(ask.server.fingerprint);
        }
        if self.page == Page::Login && self.advanced {
            self.toggle_advanced();
            return true;
        }
        if self.page == Page::Station && self.station_note {
            self.cancel_station_note();
            return true;
        }
        if self.page == Page::Setup
            && let Some(setup) = &mut self.fields.setup
            && setup.gender_menu
        {
            setup.gender_menu = false;
            return true;
        }
        if self.page == Page::History && self.day.take().is_some() {
            self.history = History::Days;
            return true;
        }
        let Some(previous) = self.trail.pop() else {
            if self.page.tab() && self.page != Page::Home {
                self.tab(Page::Home);
                return true;
            }
            return false;
        };
        match self.page {
            Page::Entry => {
                self.amounts.remove(&Prompt::FinishedFeed);
            }
            Page::Approve => self.approve = None,
            Page::Confirm(Confirm::ArchiveName(_)) => self.fields.set("archive-name", ""),
            Page::DeletionCode => self.fields.set("deletion", ""),
            Page::Mail => {
                self.fields.set("sign-in-code", "");
                self.fields.set("link", "");
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(engine) = &self.engine {
                    engine.remember_email(None);
                }
            }
            Page::PasteLink => self.fields.set("link", ""),
            Page::AppLink => self.app_link_token = None,
            Page::Device => {
                self.pairing = None;
                self.transfer = None;
                self.requests.retain(|r| !matches!(r, Request::Poll(_)));
            }
            Page::Redirect => self.redirect_deadline = None,
            _ => {}
        }
        self.delete_until = None;
        self.picker = None;
        self.page = previous;
        self.error = None;
        true
    }

    /// Leaves Settings from any depth. `back` goes up one page.
    pub fn close_settings(&mut self) {
        if self.busy() {
            return;
        }
        while self.trail.last().is_some_and(|page| page.in_settings()) {
            self.trail.pop();
        }
        self.back();
    }

    pub fn open_os_settings(&mut self) {
        if crate::platform::open_settings().is_none() {
            self.warn(
                "Couldn’t open your device’s settings. Open them yourself and choose Bubsie.",
            );
        }
    }

    pub fn root(&mut self, page: Page) {
        self.picker = None;
        self.trail.clear();
        self.delete_until = None;
        self.page = page;
        self.error = None;
    }

    pub fn tab(&mut self, page: Page) {
        self.root(page);
        self.day = None;
        self.mark = None;
        if page == Page::Growth
            && let Some(id) = self.journal.selected
        {
            self.enqueue(Request::Growth(id));
        }
        if page == Page::History {
            self.history_tab(self.history);
        }
    }

    pub fn station(&mut self, station: bool) {
        self.cancel_station_note();
        self.journal.prefs.station = station;
        #[cfg(any(test, target_os = "ios", target_os = "android"))]
        if !station {
            self.check_delivery();
        }
        self.persist();
        self.root(if station { Page::Station } else { Page::Home });
    }

    pub fn choose_baby(&mut self, id: Id) {
        self.journal.selected = Some(id);
        self.variants.clear();
        self.amounts.clear();
        self.cancel_station_note();
        self.day = None;
        self.reset_ranges();
        self.mark = None;
        self.metric = Metric::Weight;
        self.point = None;
        self.persist();
        self.root(if self.journal.prefs.station {
            Page::Station
        } else {
            Page::Home
        });
        self.begin_recent(id);
        self.resume_destination();
    }

    pub fn history_tab(&mut self, tab: History) {
        self.history = tab;
        self.selected_day = None;
        self.average = None;
        self.day = None;
        self.mark = None;
        self.fetch_range();
    }

    pub fn choose_week(&mut self, day: Day) {
        if day > self.today() {
            return;
        }
        self.week = sunday(day);
        self.selected_day = None;
        self.mark = None;
        if self.page == Page::Calendar {
            self.back();
        }
        self.fetch_range();
    }

    pub fn select_date(&mut self, day: Day) {
        self.day = Some(day);
        self.history = History::List;
        self.fetch_range();
    }

    pub fn fetch_range(&mut self) {
        let Some(baby) = self.baby() else { return };
        let (start, end) = match self.history {
            History::Week => (self.week, self.week + Days::new(7)),
            History::Averages => (
                history_start(self.today(), baby.birth_date),
                self.today() + Days::new(1),
            ),
            History::List if self.day.is_some() => {
                let day = self.day.unwrap_or(self.today());
                (day, day + Days::new(1))
            }
            _ => {
                self.reading = false;
                return;
            }
        };
        let (baby, start, end) = (baby.id, midnight(start), midnight(end));
        let matches = |r: &Period| r.baby == baby && r.from == start && r.to == end;
        if !self.range.as_ref().is_some_and(matches) {
            let previous = self.range.take();
            self.range = self
                .cached_ranges
                .iter()
                .position(matches)
                .and_then(|i| self.cached_ranges.remove(i));
            if let Some(old) = previous {
                self.cached_ranges.push_front(old);
                self.cached_ranges.truncate(5);
            }
        }
        self.reading = true;
        self.read_failed = false;
        self.requests
            .retain(|r| !matches!(r, Request::Range { .. }));
        self.enqueue(Request::Range { baby, start, end });
    }

    pub fn toast(&mut self, message: impl Into<String>, undo: Option<Undo>) {
        self.toast = Some(Toast {
            text: message.into(),
            until: self.now + TimeDelta::seconds(5),
            undo,
        });
    }

    pub fn warn(&mut self, message: impl Into<String>) {
        self.error = Some(message.into());
    }

    pub fn resend_delay(&self) -> Option<i64> {
        let sent = self.last_link.as_ref()?;
        if sent.email != self.fields.get("email").to_lowercase() {
            return None;
        }
        let ms = (sent.resend_at() - self.now).num_milliseconds().max(0);
        Some((ms + 999) / 1000)
    }

    pub fn deletion_delay(&self) -> i64 {
        let Some(deadline) = self.deletion_resend_at else {
            return 0;
        };
        ((deadline - self.now).num_milliseconds().max(0) + 999) / 1000
    }

    pub fn request_deletion(&mut self) {
        if self.owner.is_none() || self.busy() {
            return;
        }
        if self.deletion_delay() > 0 {
            if self.page == Page::DeleteAccount {
                self.open(Page::DeletionCode);
            }
            return;
        }
        self.submit(Request::SendDeletionCode);
    }

    pub fn review_deletion(&mut self) {
        let code = self.fields.get("deletion");
        if self.page != Page::DeletionCode || self.busy() {
            return;
        }
        if code.len() != 8 || !code.bytes().all(|b| b.is_ascii_digit()) {
            self.warn("Enter the 8 digits from your account deletion email.");
            return;
        }
        self.open(Page::Confirm(Confirm::Account));
    }

    pub fn send_link(&mut self) {
        if self.editing_server() {
            self.warn("Save your server address before signing in.");
            return;
        }
        let email = self.fields.get("email").to_lowercase();
        if !valid_email(&email) {
            self.warn("Enter a valid email address.");
            return;
        }
        if crate::api::is_demo(&self.web) {
            let Some(password) = self.fields.optional("password") else {
                self.warn("Enter the demo password.");
                return;
            };
            self.submit(Request::Demo { email, password });
            return;
        }
        if self.resend_delay().is_some_and(|seconds| seconds > 0) {
            if self.page != Page::Mail {
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(engine) = &self.engine {
                    engine.remember_email(self.last_link.as_ref());
                }
                self.open(Page::Mail);
            }
            return;
        }
        self.submit(Request::SendLink(email));
    }

    pub(crate) fn email_sent(&mut self, mail: SignInEmail) {
        #[cfg(target_arch = "wasm32")]
        let _ = crate::browser::share_destination(&mail.email);
        self.fields.set("email", &mail.email);
        self.fields.set("sign-in-code", "");
        self.fields.set("link", "");
        self.last_link = Some(mail);
        if self.page == Page::Mail {
            self.toast("Check your inbox for a new email", None);
        } else {
            self.open(Page::Mail);
        }
    }

    pub fn sign_in_request(&self) -> Option<Id> {
        self.last_link.as_ref()?.request_id
    }

    pub fn verify_code(&mut self) {
        if self.page != Page::Mail || self.owner.is_some() || self.busy() {
            return;
        }
        let Some(request_id) = self.sign_in_request() else {
            return;
        };
        let code = self
            .fields
            .get("sign-in-code")
            .replace(char::is_whitespace, "");
        if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
            self.warn("Enter the six digits from your sign-in email.");
            return;
        }
        self.submit(Request::VerifyCode { request_id, code });
    }

    pub fn continue_in_browser(&mut self) {
        if self.page == Page::AppLink
            && self.owner.is_none()
            && let Some(token) = self.app_link_token
        {
            self.submit(Request::Verify(token.to_string()));
        }
    }

    pub fn verify_link(&mut self) {
        let raw = self.fields.get("link").to_owned();
        if let Ok(token) = Id::parse_str(raw.trim()) {
            self.submit(Request::Verify(token.to_string()));
        } else {
            self.open_link(&raw);
        }
    }

    pub fn login_server(&self) -> &Url {
        // Invitations and pairing codes are meaningful only at their source.
        #[cfg(target_arch = "wasm32")]
        if self.join.is_none()
            && self.approve.is_none()
            && self.destination.is_none()
            && let Some(web) = &self.preferred_server
        {
            return web;
        }
        &self.web
    }

    pub fn toggle_advanced(&mut self) {
        self.advanced = !self.advanced;
        self.error = None;
        self.toast = None;
        if self.advanced {
            self.fields
                .set("server", self.login_server().origin().ascii_serialization());
        }
    }

    pub fn editing_server(&self) -> bool {
        self.page == Page::Login
            && self.advanced
            && self.fields.get("server") != self.login_server().origin().ascii_serialization()
    }

    pub fn connect(&mut self) {
        let web = match origin(self.fields.get("server")) {
            Ok(web) => web,
            Err(error @ crate::api::Error::Insecure) => {
                self.warn(error.message());
                return;
            }
            Err(_) => {
                self.warn("Enter a server URL like https://family.example.com without a password or sign-in code.");
                return;
            }
        };
        if self.page == Page::Redirect {
            let Some(code) = self.code() else { return };
            if web == self.web {
                self.warn("You’re already using this server.");
                return;
            }
            self.submit(Request::Redirect { code, web });
        } else if self.page == Page::Login && self.advanced {
            self.submit(Request::SaveServer(web));
        }
    }

    pub fn code(&mut self) -> Option<String> {
        let code = device_code(self.fields.get("code"));
        if code.is_none() {
            self.warn("Enter the 8 characters on your other device.");
        }
        code
    }

    pub fn approve_code(&mut self) {
        let Some(code) = self.code() else { return };
        if self.owner.is_none() {
            #[cfg(target_arch = "wasm32")]
            let _ = crate::browser::remember_destination(&format!("/auth/approve?code={code}"));
            self.approve = Some(code);
            self.root(Page::Login);
        } else {
            self.submit(Request::Approve(code));
        }
    }

    pub fn join(&mut self) {
        let Some(code) = invite_code(self.fields.get("join")) else {
            self.warn("Enter the 8 characters from the invite.");
            return;
        };
        self.submit(Request::Join(code));
    }

    pub fn invite(&mut self) {
        let email = self.fields.get("invite").to_lowercase();
        if !valid_email(&email) {
            self.warn("Enter a valid email address.");
            return;
        }
        self.submit(Request::Invite(email));
    }

    pub fn passkey(&mut self, register: bool) {
        let email = self.fields.get("email");
        let email = (!email.is_empty()).then(|| email.to_string());
        self.submit(Request::StartPasskey { register, email });
    }

    pub fn confirm(&mut self, action: Confirm) {
        match action {
            #[cfg(any(target_os = "android", test, feature = "scenes"))]
            Confirm::PinPartnerTimers(id) => {
                if self.page == Page::Confirm(action) && !self.busy() {
                    self.set_partner_pinning(id, true);
                    self.back();
                }
            }
            Confirm::Account => {
                if self.page == Page::Confirm(Confirm::Account) && self.owner.is_some() {
                    self.submit(Request::DeleteAccount(
                        self.fields.get("deletion").to_owned(),
                    ));
                }
            }
            Confirm::Archive(id) => {
                self.fields.set("archive-name", "");
                self.page = Page::Confirm(Confirm::ArchiveName(id));
            }
            Confirm::ArchiveName(id) => {
                if let Some(baby) = self
                    .journal
                    .profile
                    .as_ref()
                    .and_then(|p| p.my_babies.iter().find(|b| b.id == id))
                {
                    let typed = &self.fields.read("archive-name").text;
                    if self.page == Page::Confirm(action)
                        && !typed.trim().is_empty()
                        && typed.trim() == baby.name.trim()
                    {
                        self.submit(Request::Archive(
                            id,
                            baby.name.clone(),
                            Some(typed.to_string()),
                        ));
                    }
                }
            }
            Confirm::Resolve(id) => {
                if self.journal.discard_conflict(id) {
                    self.persist();
                    self.refresh();
                }
                self.back();
            }
            Confirm::Certificate => {
                if let Some(ask) = &self.untrusted {
                    self.submit(Request::TrustServer(ask.server.clone()));
                }
            }
            Confirm::Passkey(id) => self.submit(Request::Revoke(id)),
            Confirm::SignOut if self.recovering() => self.discard_recovery(),
            Confirm::SignOut => self.submit(Request::SignOut),
        }
    }

    pub fn feedback(&self, tx: &mut Tx) {
        tx.haptic(rune::Haptic::Selection);
        #[cfg(target_arch = "wasm32")]
        crate::browser::vibrate();
        if self.journal.prefs.chime_enabled() {
            crate::platform::chime();
        }
    }

    pub fn toggle_night_mode(&mut self, tx: &mut Tx) {
        self.preferences(|prefs| prefs.night_mode = !prefs.night_mode);
        tx.haptic(rune::Haptic::Selection);
    }

    pub fn toggle_voice(&mut self, tx: &mut Tx) {
        self.voice_off = !self.voice_off;
        self.persist();
        #[cfg(all(target_os = "android", feature = "android-voice"))]
        if self.voice_off {
            crate::platform::stop_voice();
        }
        tx.haptic(rune::Haptic::Selection);
    }

    pub fn field(&mut self, key: &'static str) -> &mut TextEdit {
        self.fields.edit(key)
    }
}

fn valid_email(email: &str) -> bool {
    email
        .split_once('@')
        .is_some_and(|(name, host)| !name.is_empty() && host.contains('.') && !host.contains('@'))
        && !email.contains(char::is_whitespace)
}

#[cfg(any(target_os = "android", target_os = "ios", test))]
mod home_widgets;
#[cfg(any(test, target_os = "android"))]
mod widget;
#[cfg(any(target_os = "android", target_os = "ios", test))]
pub use home_widgets::HandledTap;
#[cfg(any(test, target_os = "android"))]
pub(crate) use home_widgets::present;
