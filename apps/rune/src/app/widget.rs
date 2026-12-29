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
    home: super::home_widgets::Facts,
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
            latest(Kind::Sleep).map(|e| (e.id, self.journal.paused.contains(&e.id))),
            latest(Kind::Feed).map(|e| (e.id, self.journal.paused.contains(&e.id))),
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
            home: self.home_widgets(&events)?,
        })
    }

    pub(super) fn widget_loading(&self) -> bool {
        self.page == super::Page::Loading || self.waiting_for_recent.is_some()
    }

    pub(super) fn handle_widget_command(&mut self, command: &str) {
        if !command
            .split_once('\n')
            .is_some_and(|(action, scope)| self.widget_action(scope, action))
        {
            self.toast(
                "Nothing logged. Check the current activity and try again.",
                None,
            );
        }
    }

    pub(crate) fn widget_action(&mut self, scope: &str, action: &str) -> bool {
        let Some(view) = self.widget().filter(|v| v.scope == scope) else {
            return false;
        };
        let controls = self.controls();
        let start = |key: &str| {
            let timer = &controls[key];
            timer["create"]
                .as_str()
                .or_else(|| timer["toggle"].as_str())
        };
        let command = match action {
            "diaper" => controls["diaper"]["create"].as_str(),
            "feed" if !view.feeding => start("feed"),
            "sleep" if !view.sleeping => start("sleep"),
            "wake" if view.sleeping => controls["sleep"]["finish"].as_str(),
            _ => return false,
        };
        command.is_some_and(|value| self.control(value))
    }
}
