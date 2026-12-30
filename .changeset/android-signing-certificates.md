---
"@bubsie/api": patch
"@bubsie/web": patch
---

`BUBSIE_API_ANDROID_CERTIFICATE_SHA256` and
`BUBSIE_WEB_ANDROID_CERTIFICATE_SHA256` accept several fingerprints separated
by commas, because Google Play signs one app with more than one key.
