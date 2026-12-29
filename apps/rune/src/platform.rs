use crate::engine::{Inbox, Notice};

#[cfg(target_os = "android")]
#[allow(unsafe_code)]
mod android;
#[cfg(target_os = "android")]
pub use android::{clear_widget, connect_controls, exchange_widget, passkey, publish_controls};
#[cfg(target_os = "ios")]
#[allow(unsafe_code)]
mod ios;
#[cfg(target_os = "ios")]
pub use ios::{exclude_journal_from_backup, passkey};

const CANCELLED: &str = "Passkey cancelled or unavailable. Try again or use an email link.";

#[cfg(target_arch = "wasm32")]
pub use crate::browser::{Autofill, chime};

#[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
pub fn next_prompt() -> i64 {
    use std::sync::atomic::{AtomicI64, Ordering};
    static NEXT: AtomicI64 = AtomicI64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[cfg(target_os = "android")]
use android as mobile;
#[cfg(target_os = "ios")]
use ios as mobile;

#[cfg(any(target_os = "ios", target_os = "android"))]
pub struct Autofill {
    pub id: i64,
}

#[cfg(any(target_os = "ios", target_os = "android"))]
impl Autofill {
    pub fn start(web: url::Url, inbox: Inbox) -> Self {
        let id = next_prompt();
        std::thread::spawn(move || {
            if let Some(options) = pollster::block_on(crate::api::Api::autofill(web)) {
                inbox.deliver(Notice::AutofillOptions(id, options));
            }
        });
        Self { id }
    }

    pub fn present(&self, options: String, inbox: Inbox) {
        mobile::suggest(self.id, options, inbox);
    }
}

#[cfg(any(target_os = "ios", target_os = "android"))]
impl Drop for Autofill {
    fn drop(&mut self) {
        mobile::dismiss(self.id);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn chime() {
    std::thread::spawn(|| {
        let samples = (0..7200)
            .map(|i| {
                let t = i as f32 / 48000.;
                (t * 880. * std::f32::consts::TAU).sin() * 0.1 * (-38. * t).exp()
            })
            .collect();
        if let Ok(clip) = rune::AudioClip::from_pcm_f32(48000, 1, samples)
            && let Ok(player) = rune::AudioClipPlayer::open(clip)
        {
            player.play();
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    });
}

#[cfg(target_arch = "wasm32")]
pub fn passkey(register: bool, options: String, inbox: Inbox) {
    wasm_bindgen_futures::spawn_local(async move {
        let result = crate::browser::passkey(register, &options)
            .await
            .ok()
            .and_then(|value| value.as_string())
            .ok_or_else(|| CANCELLED.to_owned());
        inbox.deliver(Notice::Credential(result));
    });
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
pub fn passkey(_: bool, _: String, inbox: Inbox) {
    inbox.deliver(Notice::Credential(Err(CANCELLED.to_owned())));
}
