---
"@bubsie/web": minor
---

The phone apps only connect to servers over HTTPS. If your home server uses a
certificate you made yourself, the app shows its fingerprint and asks whether to
trust it. Self-hosters using an `http://` address on their network need to
switch the server to HTTPS before updating the app.
