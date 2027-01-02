use super::State;
use crate::{
    api::AppleDelivery,
    model::{Id, PushChoice},
    platform::Os,
};

impl State {
    pub(crate) fn can_pin_partner_timers(&self) -> bool {
        self.os == Os::Android
            && self.live_updates_allowed
            && self.timers_allowed == Some(true)
            && self.journal.prefs.timer_status_bar
            && !self.journal.prefs.station
    }

    pub(crate) fn set_partner_pinning(&mut self, baby: Id, enabled: bool) {
        if enabled && !self.can_pin_partner_timers() {
            return;
        }
        if self
            .journal
            .profile
            .as_ref()
            .is_some_and(|p| p.my_babies.iter().any(|b| b.id == baby))
        {
            self.preferences(|prefs| {
                prefs.pin_partner_timers.insert(baby, enabled);
            });
        }
    }

    pub(crate) fn hosted_push(&self) -> bool {
        self.web.as_str() == "https://bubsie.app/"
            && self.owner.as_ref().is_some_and(|owner| {
                owner.server.web == self.web
                    && owner.server.api.origin().ascii_serialization() == "https://api.bubsie.app"
            })
    }

    pub(crate) fn ntfy_selected(&self) -> bool {
        self.os == Os::Android
            && self.journal.prefs.partner_push
            && self.delivery.as_ref().is_none_or(|d| d.ntfy)
    }

    fn offered_push(&self) -> Option<PushChoice> {
        let delivery = self.delivery.as_ref()?;
        match self.os {
            Os::Android if !self.ntfy_selected() => delivery
                .fcm
                .as_ref()
                .map(|p| PushChoice::Firebase(p.route())),
            Os::Ios if self.apple_push_supported => delivery.apple.map(|mode| PushChoice::Apple {
                relay: mode == AppleDelivery::Relay,
            }),
            _ => None,
        }
    }

    pub(crate) fn uses_server_push(&self) -> bool {
        let Some(offered) = self.offered_push() else {
            return false;
        };
        let choice = &self.journal.prefs.push_choice;
        *choice == offered || (*choice == PushChoice::ServerDefault && self.hosted_push())
    }

    #[cfg(any(target_os = "android", target_os = "ios", test))]
    pub(crate) fn active_fcm(&self) -> Option<&crate::api::AndroidProject> {
        if self.os != Os::Android || !self.uses_server_push() {
            return None;
        }
        self.delivery.as_ref()?.fcm.as_ref()
    }

    pub(crate) fn needs_push_choice(&self) -> bool {
        self.offered_push().is_some()
            && self.journal.prefs.push_choice != PushChoice::Off
            && !self.uses_server_push()
    }

    pub(crate) fn choose_push(&mut self, enabled: bool) {
        let choice = if enabled {
            self.offered_push().unwrap_or(PushChoice::ServerDefault)
        } else {
            PushChoice::Off
        };
        let ntfy = enabled && self.os == Os::Android && choice == PushChoice::ServerDefault;
        self.push_status = "";
        self.preferences(|p| {
            p.push_choice = choice;
            p.partner_push = ntfy;
        });
        if enabled && self.timers_allowed == Some(false) {
            self.open_os_settings();
        }
    }

    #[cfg(any(test, target_os = "android", target_os = "ios"))]
    pub(super) fn check_delivery(&mut self) {
        if matches!(self.os, Os::Android | Os::Ios)
            && !self.journal.prefs.station
            && let Some(owner) = self.owner.clone()
        {
            self.enqueue(crate::api::Request::TimerDelivery(Box::new(owner)));
        }
    }

    #[cfg(any(test, target_os = "android", target_os = "ios"))]
    pub(super) fn offer_delivery(&mut self) -> bool {
        if self.delivery_prompted
            || self.page != super::Page::Home
            || !self.ready()
            || self.journal.prefs.station
            || self.journal.prefs.timers.is_empty()
            || !self.needs_push_choice()
            || self.busy()
        {
            return false;
        }
        self.delivery_prompted = true;
        let page = if self.os == Os::Ios {
            super::Setting::LiveActivities
        } else {
            super::Setting::TimerNotifications
        };
        self.open(super::Page::Setting(page));
        true
    }
}
