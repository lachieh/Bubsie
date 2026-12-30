# First Google Play release

Play needs these steps once. After them, use the
[update steps](../README.md#google-play).

## 1. Open the app

The app is **Bubsie** (`app.bubsie.mobile`) in the Hellotimber, LLC account
in [Play Console](https://play.google.com/console).

Keep Play App Signing on. Google then holds the key that signs what people
install, and ours only proves that an upload came from us.

## 2. Give CI access

GitHub signs in to Google with its own identity, so there is no Google key to
store. As a Google Cloud administrator, run
[setup-google-play.sh](../../../scripts/setup-google-play.sh) in
[Cloud Shell](https://shell.cloud.google.com). It creates the publisher
account, lets only this repository's `google-play` environment on `main` use
it, and prints two values. Set them as variables on that environment.

In Play Console, under **Users and permissions**, invite the publisher's email
for Bubsie only. Let it view app information and release to testing tracks
and production.

The upload key is in the `project-bubsie` vault. The same environment holds
copies of it as secrets.

| Secret                          | Vault field                          |
| ------------------------------- | ------------------------------------ |
| `ANDROID_UPLOAD_KEYSTORE`       | `android-upload-keystore/keystore`   |
| `ANDROID_UPLOAD_STORE_PASSWORD` | `android-upload-keystore/credential` |
| `ANDROID_UPLOAD_ALIAS`          | `android-upload-key/username`        |
| `ANDROID_UPLOAD_KEY_PASSWORD`   | `android-upload-key/credential`      |

Set the repository variable `PLAY_PUBLISHING` to `true`, so that production
deployments publish the app.

## 3. Invite testers

Build 383 (0.8.0) was uploaded by hand on December 30, 2026. Add people under
**Internal testing → Testers**, then share the
[invite link](https://play.google.com/apps/internaltest/4699227229492915322).
Only people on the list can join, up to 100.

## 4. Turn on verified links and passkeys

Under **Protected with Play → App signing**, copy the SHA-256 fingerprints of
the classical key, the post-quantum key and the previous key. Android 17
checks the new pair and older versions check a classical key, so all three are
needed. The Digital Asset Links snippet on that page lists only one. The
upload key's fingerprint won't work.

Join the three with commas, no spaces. Set them as
`BUBSIE_WEB_ANDROID_CERTIFICATE_SHA256` on the production web app and
`BUBSIE_API_ANDROID_CERTIFICATE_SHA256` on the API, then deploy both.
[assetlinks.json](https://bubsie.app/.well-known/assetlinks.json) should
then list `app.bubsie.mobile`. Until it does, passkeys don't work in the
Play build and email links open the browser.

## 5. Complete the store listing and declarations

An owner of the account answers the declarations. They are legal statements.

- **Privacy policy**: `https://bubsie.app/privacy`
- **Account deletion**: `https://bubsie.app/account/delete`
- **App access**: sign-in is by email, so give reviewers an account that
  works without your inbox, with fictional records.
- **Data safety**, **Health apps**, **Content rating**, **Ads** (none) and
  **Target audience** (adults). Compare the answers with the
  [policy text](../../web/src/lib/privacy.json).
- **Store listing**: a 512 px icon, a 1024 x 500 feature graphic and at least
  two phone screenshots.

Short description:

> A calm, shared log for feeds, sleep, diapers and pumping.

Full description:

> Bubsie is a shared baby care log for tired parents and the people who help
> them. Log a feed, a nap or a diaper with one thumb, and everyone caring for
> your baby sees it.
>
> - Time feeds, sleep and pumping. Start on one phone and finish on another.
> - Log offline. Entries sync when you reconnect.
> - See the day and week at a glance, and follow growth on WHO charts.
> - Start timers and log diapers from home screen widgets, notifications and
>   Quick Settings.
> - Leave a spare phone or tablet by the changing table as a station.
> - Bring your own server if you'd rather host your family's log yourself.
>
> Bubsie has no ads and doesn't sell your family's data. It keeps records and
> isn't a medical device.

## 6. Go to production

Once Play has approved the app and the internal build works on a phone, run
the **Google Play** workflow with `promote` at 100 percent. Play doesn't
offer staged rollouts for a first release.
