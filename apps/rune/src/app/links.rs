use url::Url;

use super::{History, Page, State};
use crate::{
    api::Request,
    forms::{device_code, invite_code, parse_date},
    model::{Day, Id},
    reports::sunday,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Destination {
    Home,
    Pump,
    Growth,
    List(Option<Day>),
    Days,
    Week(Day),
    Averages,
}

impl Destination {
    fn parse(url: &Url, today: Day) -> Option<Self> {
        let param = |key| {
            url.query_pairs()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.into_owned())
        };
        let date = |key| {
            param(key)
                .and_then(|s| parse_date(&s).ok())
                .filter(|d| *d <= today)
        };
        let view = param("view");
        let requested = match url.path() {
            "/rune" | "/rune/" => view.as_deref(),
            "/dashboard" => Some("today"),
            "/dashboard/pump" => Some("pump"),
            "/dashboard/growth" => Some("growth"),
            "/history" | "/history/list" => Some("list"),
            "/history/days" => Some("days"),
            "/history/week" => Some("week"),
            "/history/averages" => Some("averages"),
            _ => return None,
        };
        Some(match requested {
            Some("pump") => Self::Pump,
            Some("growth") => Self::Growth,
            Some("list") => Self::List(date("date")),
            Some("days") => Self::Days,
            Some("week") => Self::Week(sunday(date("week").unwrap_or(today))),
            Some("averages") => Self::Averages,
            Some("today") | None => Self::Home,
            _ => return None,
        })
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn path(self) -> String {
        let query = match self {
            Self::Home => return "/rune".into(),
            Self::Pump => "pump".into(),
            Self::Growth => "growth".into(),
            Self::List(None) => "list".into(),
            Self::List(Some(date)) => format!("list&date={date}"),
            Self::Days => "days".into(),
            Self::Week(date) => format!("week&week={date}"),
            Self::Averages => "averages".into(),
        };
        format!("/rune?view={query}")
    }
}

// A phone can be connected to a deployment that predates /rune. Share the
// original web routes there so recipients without the app still have a page.
fn code_link(web: &Url, path: &str, action: &str, code: &str) -> Url {
    let (path, key) = if cfg!(target_arch = "wasm32") {
        ("/rune", action)
    } else {
        (path, "code")
    };
    let mut url = web.join(path).expect("Bubsie web origin");
    url.query_pairs_mut().append_pair(key, code);
    url
}

impl State {
    pub fn invitation_url(&self, code: &str) -> Url {
        code_link(&self.web, "/dashboard/join", "join", code)
    }

    pub fn pairing_url(web: &Url, code: &str) -> Url {
        code_link(web, "/auth/approve", "approve", code)
    }

    pub fn week_url(&self) -> String {
        #[cfg(target_arch = "wasm32")]
        let path = Destination::Week(self.week).path();
        #[cfg(not(target_arch = "wasm32"))]
        let path = format!("/history/week?week={}", self.week);
        self.web.join(&path).expect("Bubsie web origin").into()
    }

    pub(super) fn resume_destination(&mut self) {
        if self.page.tab()
            && self.baby().is_some()
            && let Some(target) = self.destination.take()
        {
            self.go_to(target);
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn resume_browser_link(&mut self, verified: bool) {
        if let Ok(Some(path)) = crate::browser::take_destination(verified)
            && self.pending_link.is_none()
            && self.join.is_none()
            && self.approve.is_none()
            && let Ok(url) = self.web.join(&path)
            && url.origin() == self.web.origin()
            && url.path() == "/rune"
        {
            if let Some((_, code)) = url.query_pairs().find(|(key, _)| key == "join") {
                self.join = invite_code(&code);
            } else if let Some((_, code)) = url.query_pairs().find(|(key, _)| key == "approve") {
                self.approve = device_code(&code);
            } else {
                self.destination = Destination::parse(&url, self.today());
            }
        }
    }

    pub(super) fn go_to(&mut self, target: Destination) {
        if self.baby().is_none() {
            self.destination = Some(target);
            #[cfg(target_arch = "wasm32")]
            if self.owner.is_none() {
                let _ = crate::browser::remember_destination(&target.path());
            }
            return;
        }
        if self.journal.prefs.station {
            self.root(Page::Station);
            return;
        }
        match target {
            Destination::Home => self.tab(Page::Home),
            Destination::Pump => self.tab(Page::Pump),
            Destination::Growth => self.tab(Page::Growth),
            other => {
                self.root(Page::History);
                match other {
                    Destination::List(Some(day)) => self.select_date(day),
                    Destination::List(None) => self.history_tab(History::List),
                    Destination::Days => self.history_tab(History::Days),
                    Destination::Week(date) => {
                        self.week = date;
                        self.history_tab(History::Week);
                    }
                    Destination::Averages => self.history_tab(History::Averages),
                    _ => unreachable!(),
                }
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn publish_location(&mut self) {
        let root = self.trail.first().copied().unwrap_or(self.page);
        let destination = match root {
            Page::Loading => return,
            Page::Pump => Destination::Pump,
            Page::Growth => Destination::Growth,
            Page::History => match self.history {
                History::List => Destination::List(self.day),
                History::Week => Destination::Week(self.week),
                History::Days => Destination::Days,
                History::Averages => Destination::Averages,
            },
            _ => Destination::Home,
        };
        let key = (destination, self.trail.len());
        if self.published != Some(key) {
            self.published = Some(key);
            crate::browser::navigate(&destination.path(), self.trail.len());
        }
    }

    pub fn open_link(&mut self, raw: &str) {
        if self.page == Page::Loading || self.recovering() {
            self.pending_link = Some(raw.to_owned());
            return;
        }
        let Ok(url) = Url::parse(raw.trim()) else {
            self.warn("Paste the full link from your email.");
            return;
        };
        if url.origin() != self.web.origin()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            self.warn(
                "This link belongs to a different server. Select its server before opening it.",
            );
            return;
        }
        let value = |key| {
            url.query_pairs()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.into_owned())
        };
        let path = url.path().trim_end_matches('/');
        #[cfg(target_arch = "wasm32")]
        if path == "/rune" && url.fragment().is_some_and(|f| f.starts_with("station=")) {
            if self.owner.is_some() {
                self.warn("Sign out before pairing this station.");
            } else if let Some(transfer) = super::Transfer::incoming(&url) {
                self.transfer = Some(transfer);
                self.open(Page::Device);
            } else {
                self.warn("This pairing link is incomplete. Get a new code on the station.");
            }
            return;
        }
        match path {
            "/auth/verify" | "/rune" if value("token").is_some() => {
                if self.owner.is_some() {
                    self.warn("Sign out before opening another sign-in link.");
                    return;
                }
                let Some(token) = value("token").and_then(|t| Id::parse_str(&t).ok()) else {
                    self.warn("The link is incomplete.");
                    return;
                };
                if let Some(join) = value("join") {
                    let Some(code) = invite_code(&join) else {
                        self.warn(
                            "This invitation is incomplete. Ask your partner for a new link.",
                        );
                        return;
                    };
                    self.join = Some(code);
                }
                self.submit(Request::Verify(token.to_string()));
            }
            "/auth/approve" | "/rune" if value("approve").is_some() || path == "/auth/approve" => {
                let Some(code) = value("approve")
                    .or_else(|| value("code"))
                    .and_then(|code| device_code(&code))
                else {
                    self.warn("This pairing link is incomplete. Scan the station’s code again.");
                    return;
                };
                self.fields.set("code", code);
                self.open(Page::Approve);
            }
            "/dashboard/join" | "/rune" if value("join").is_some() || path == "/dashboard/join" => {
                let Some(code) = value("join")
                    .or_else(|| value("code"))
                    .and_then(|code| invite_code(&code))
                else {
                    self.warn("This invitation is incomplete. Ask your partner for a new link.");
                    return;
                };
                if self.owner.is_some() {
                    if self
                        .journal
                        .profile
                        .as_ref()
                        .is_some_and(|p| p.my_household.is_some())
                    {
                        self.warn("You’re already part of a family on Bubsie.");
                        return;
                    }
                    self.fields.set("join", code);
                    self.open(Page::Join);
                } else {
                    #[cfg(target_arch = "wasm32")]
                    let _ = crate::browser::remember_destination(&format!("/rune?join={code}"));
                    self.join = Some(code);
                    self.root(Page::Login);
                    self.toast("Sign in to accept the family invitation.", None);
                }
            }
            _ => {
                if let Some(target) = Destination::parse(&url, self.today()) {
                    self.go_to(target);
                } else {
                    self.warn("Paste a Bubsie sign-in, invite or pairing link.");
                }
            }
        }
    }
}
