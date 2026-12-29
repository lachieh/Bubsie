---
"@bubsie/web": minor
"@bubsie/api": minor
---

The Rune app, already used on iOS and Android, is now Bubsie in the browser too. It replaces the original web app the next time you open it, at the same address and from the same home screen icon. Your sign-in, units, station mode and unsent entries carry over. Once opened, it also starts without a connection.

An entry logged offline before 0.6.0 may not say which child it was for. If you have more than one, it shows as Not saved until you check it and tap Retry. A device that hasn't been used for 30 days needs to sign in again.

The `/rune` address is gone. Sign-in links and invitations always open `/auth/verify`, and `requestMagicLink` and `invitePartner` no longer take a `rune` argument.

Self-hosted servers should update the API and web images together.
