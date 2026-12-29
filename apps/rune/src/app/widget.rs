use super::State;
use crate::model::{Kind, clock, duration, local_day};
use crate::reports::Summary;
use serde::Serialize;

#[derive(Serialize)]
pub(crate) struct Widget {
    pub scope: String,
    name: String,
    feed: String,
    diaper: String,
    sleep: String,
    observed: String,
    timer: String,
    started: Option<i64>,
    sleeping: bool,
    feeding: bool,
}

impl State {
    pub(crate) fn widget(&self) -> Option<Widget> {
        let owner = self.owner.as_ref()?;
        let baby = self.baby()?;
        if !self.ready()
            || self.web != owner.server.web
            || self.journal.profile.as_ref()?.me.id != owner.user
        {
            return None;
        }
        let events = self.events();
        let latest = |kind| events.iter().find(|e| e.kind() == kind);
        let running = |kind| events.iter().find(|e| e.kind() == kind && e.running());
        let recent = |kind| {
            latest(kind).map_or_else(
                || "—".into(),
                |e| {
                    let day = local_day(e.started_at);
                    format!(
                        "{} {} · {}",
                        day.format("%b %-d"),
                        clock(e.started_at),
                        e.details.summary(&self.journal.prefs)
                    )
                },
            )
        };
        let timer = events.iter().find(|e| e.running());
        let scope = serde_json::to_string(&(
            owner,
            baby.id,
            latest(Kind::Diaper).map(|e| e.id),
            running(Kind::Sleep).map(|e| e.id),
            running(Kind::Feed).map(|e| e.id),
        ))
        .ok()?;
        let sleep = Summary::day(self.today(), &events, self.now).sleep;
        Some(Widget {
            scope,
            observed: format!("{} {}", self.today().format("%b %-d"), clock(self.now)),
            name: baby.name.clone(),
            feed: recent(Kind::Feed),
            diaper: recent(Kind::Diaper),
            sleep: if sleep.is_zero() {
                "0m".into()
            } else {
                duration(sleep)
            },
            timer: timer.map_or_else(String::new, |e| e.kind().label().into()),
            started: timer.map(|e| e.started_at.timestamp_millis()),
            sleeping: running(Kind::Sleep).is_some(),
            feeding: running(Kind::Feed).is_some(),
        })
    }

    pub(super) fn widget_loading(&self) -> bool {
        self.page == super::Page::Loading || self.waiting_for_recent.is_some()
    }

    pub(crate) fn widget_action(&mut self, scope: &str, action: &str) -> bool {
        let Some(view) = self.widget().filter(|v| v.scope == scope) else {
            return false;
        };
        match action {
            "diaper" => self.quick(Kind::Diaper),
            "feed" if !view.feeding => {
                self.variants.remove(&Kind::Feed);
                self.quick(Kind::Feed);
            }
            "sleep" if !view.sleeping => self.quick(Kind::Sleep),
            "wake" if view.sleeping => {
                if let Some(e) = self
                    .events()
                    .iter()
                    .find(|e| e.kind() == Kind::Sleep && e.running())
                {
                    self.stop(e.id);
                }
            }
            _ => return false,
        }
        true
    }
}
