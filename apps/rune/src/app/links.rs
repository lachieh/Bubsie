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
        Some(match url.path() {
            "/dashboard" => Self::Home,
            "/dashboard/pump" => Self::Pump,
            "/dashboard/growth" => Self::Growth,
            "/history" | "/history/list" => Self::List(date("date")),
            "/history/days" => Self::Days,
            "/history/week" => Self::Week(sunday(date("week").unwrap_or(today))),
            "/history/averages" => Self::Averages,
            _ => return None,
        })
    }

    pub(super) fn path(self) -> String {
        match self {
            Self::Home => "/dashboard".into(),
            Self::Pump => "/dashboard/pump".into(),
            Self::Growth => "/dashboard/growth".into(),
            Self::List(None) => "/history/list".into(),
            Self::List(Some(date)) => format!("/history/list?date={date}"),
            Self::Days => "/history/days".into(),
            Self::Week(date) => format!("/history/week?week={date}"),
            Self::Averages => "/history/averages".into(),
        }
    }
}

/// Whether a page address asks for more than the log or sign-in screen.
#[cfg(target_arch = "wasm32")]
pub(super) fn has_destination(address: &str) -> bool {
    const START: [&str; 3] = ["/dashboard", "/dashboard/setup", "/auth/login"];
    Url::parse(address).is_ok_and(|url| url.query().is_some() || !START.contains(&url.path()))
}

fn code_link(web: &Url, path: &str, code: &str) -> Url {
    let mut url = web.join(path).expect("Bubsie web origin");
    url.query_pairs_mut().append_pair("code", code);
    url
}

impl State {
    pub fn invitation_url(&self, code: &str) -> Url {
        code_link(&self.web, "/dashboard/join", code)
    }

    pub fn pairing_url(web: &Url, code: &str) -> Url {
        code_link(web, "/auth/approve", code)
    }

    pub fn week_url(&self) -> String {
        let path = Destination::Week(self.week).path();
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
        {
            let code = url.query_pairs().find(|(key, _)| key == "code");
            match (url.path(), code) {
                ("/dashboard/join", Some((_, code))) => self.join = invite_code(&code),
                ("/auth/approve", Some((_, code))) => self.approve = device_code(&code),
                _ => self.destination = Destination::parse(&url, self.today()),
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
        match path {
            "/auth/verify" | "/auth/verify/web" => {
                // New links keep the token out of HTTP requests. Invitations and
                // older sign-in emails still use a query parameter.
                let fragment = url.fragment().and_then(|f| f.strip_prefix("token="));
                let legacy = value("token");
                let Some(token) = fragment
                    .or(legacy.as_deref())
                    .and_then(|t| Id::parse_str(t).ok())
                else {
                    self.warn("The link is incomplete.");
                    return;
                };
                if fragment.is_some()
                    && path == "/auth/verify"
                    && self.os == crate::platform::Os::Browser
                {
                    self.app_link_token = self.owner.is_none().then_some(token);
                    if self.page != Page::AppLink {
                        self.open(Page::AppLink);
                    }
                    return;
                }
                if self.owner.is_some() {
                    self.warn("Sign out before opening another sign-in link.");
                    return;
                }
                if fragment.is_none()
                    && let Some(join) = value("join")
                {
                    let Some(code) = invite_code(&join) else {
                        self.warn(
                            "This invitation is incomplete. Ask your partner for a new link.",
                        );
                        return;
                    };
                    self.join = Some(code);
                }
                let verify = Request::Verify(token.to_string());
                // Mail can be delivered before the server finishes its reply.
                // Keep a single tap queued even if the send later times out.
                if self
                    .current
                    .iter()
                    .chain(&self.requests)
                    .any(|r| matches!(r, Request::SendLink(_)))
                    && !self
                        .requests
                        .iter()
                        .any(|r| matches!(r, Request::Verify(_)))
                {
                    self.enqueue(verify);
                } else {
                    self.submit(verify);
                }
            }
            "/auth/approve" => {
                let Some(code) = value("code").and_then(|code| device_code(&code)) else {
                    self.warn("This pairing link is incomplete. Scan the station’s code again.");
                    return;
                };
                self.fields.set("code", code);
                self.open(Page::Approve);
            }
            "/dashboard/join" => {
                let Some(code) = value("code").and_then(|code| invite_code(&code)) else {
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
                    let _ = crate::browser::remember_destination(&format!(
                        "/dashboard/join?code={code}"
                    ));
                    self.join = Some(code);
                    self.root(Page::Login);
                    self.toast("Sign in to accept the family invitation.", None);
                }
            }
            // Station tablets start here.
            #[cfg(target_arch = "wasm32")]
            "/station" => {
                if self.baby().is_some() {
                    self.station(true);
                }
            }
            #[cfg(target_arch = "wasm32")]
            "/auth/device" => {
                if url.fragment().is_none() {
                    if self.owner.is_none() {
                        self.open(Page::Device);
                    }
                } else if self.owner.is_some() {
                    self.warn("Sign out before pairing this station.");
                } else if let Some(transfer) = super::Transfer::incoming(&url) {
                    self.transfer = Some(transfer);
                    self.open(Page::Device);
                } else {
                    self.warn("This pairing link is incomplete. Get a new code on the station.");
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
