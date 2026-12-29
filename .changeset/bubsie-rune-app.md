---
"@bubsie/api": minor
"@bubsie/db": minor
"@bubsie/web": minor
---

Add Bubsie for iOS, Android and the browser with Rune. Open `/rune` for the
canvas app with accessible controls, shared family logs, offline entry,
station pairing, history and growth charts. Servers can opt into verified
app links and native passkeys. Existing web sign-in links still work.
Choose a self-hosted server under Advanced on the sign-in screen. Bubsie
remembers the URL even before the first login.

Tap a log entry to edit it in a slide-up sheet. Your place in the log
stays put, and Save and Delete remain visible while you type.

Running timers stay visible even after 100 newer entries. Self-hosted
installations should update the API before the web and mobile apps so
the new clients can request older timers with `includeRunning`. An
app that reaches an older API keeps new logs on the device until the
server is updated.

Add a shared privacy policy and email-confirmed account deletion in the
apps and at `/privacy` and `/account/delete`. Deleting a caregiver removes
their log entries, measurements and sign-in records. Deleting the last
caregiver also removes the family. Apply the account deletion code
migration when upgrading the API.
