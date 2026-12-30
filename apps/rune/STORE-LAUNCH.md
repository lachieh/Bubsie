# Launching Bubsie on the App Store and Google Play

Use the same production origin, `https://bubsie.app`, for the signed builds,
email links and association files. The six-digit email code also works on
self-hosted installations that the stores’ builds cannot claim.

## 1. Confirm the publisher and reserve the app

- **Apple.** Confirm the publishing team belongs to Hellotimber, LLC, the
  operator named in the [privacy policy](https://bubsie.app/privacy).
  Bubsie stores sensitive family and health information. Apple asks for
  the service provider's legal entity to submit these apps. See
  [Apple’s review guidelines](https://developer.apple.com/app-store/review/guidelines/)
  sections 5.1.1(ix) and 5.1.3. Check membership, agreements, roles and
  trader status for the intended storefronts.
- **Google.** Complete organisation and contact verification in Play
  Console. The [12 testers for 14 continuous days rule](https://support.google.com/googleplay/android-developer/answer/14151465?hl=en)
  applies to new personal accounts created after November 13, 2023.
  Bubsie’s organisation account can start with internal testing.
- Confirm the public name, countries, pricing, support details and who can
  approve release. Check for existing app records and previous build
  numbers before creating one or uploading a build.

## 2. Sign the first internal builds

### iOS and iPadOS

1. In [Apple Developer](https://developer.apple.com/account/), select the
   publishing team. Copy its ten-character **Team ID** from Membership
   details. Register the explicit App IDs `app.bubsie.mobile` and
   `app.bubsie.mobile.timers`. Enable Associated Domains on the main app
   and the `group.app.bubsie.mobile` App Group on **both** targets.
2. In [App Store Connect](https://appstoreconnect.apple.com/), create or
   select the iOS app for the main bundle ID. Choose the primary language,
   SKU and team access. Sign in to the correct team in Xcode and confirm
   both targets can obtain signing certificates and provisioning profiles.
3. Build with [Apple’s required SDK](https://developer.apple.com/support/upcoming-requirements/)
   (currently Xcode 26 or later with the iOS 26 SDK or later). The app
   supports iOS 16 and up. Choose a new build number, validate the archive
   in Organizer and follow the [TestFlight instructions](README.md#testflight).
   Keep the archive and matching dSYM. An unsigned IPA cannot be submitted.

### Android

1. In [Play Console](https://play.google.com/console/), create or select
   Bubsie under the organisation. Confirm the package name
   `app.bubsie.mobile` before the first upload. The package is permanent.
2. Follow the [Android build instructions](README.md#building-for-android) with a new
   version code. The project targets [Android 16, API 36](https://support.google.com/googleplay/android-developer/answer/11926878?hl=en).
   Sign the release App Bundle (`.aab`) with the organisation’s **upload key**.
   If this is the first release, generate and back up that key securely.
   Validate the bundle with bundletool and check
   [16 KB page support](https://developer.android.com/guide/practices/page-sizes)
   on 64-bit devices.
3. Create an **internal testing** release and confirm
   [Play App Signing](https://support.google.com/googleplay/android-developer/answer/9842756?hl=en)
   is enabled. New apps get Google-generated keys by default.
   On the **Play app signing** page under **Protected with Play**, find
   **App signing key**. Copy every SHA-256 fingerprint used for delivery.
   Google’s default hybrid signing for new apps can show three, covering
   older and newer devices. Exclude the upload, debug and internal app
   sharing certificates. Install the internal release through Play.

Keep signing keys and credentials in the team’s secure storage. Only the
public Team ID and app signing fingerprints go into link configuration.

## 3. Deploy email sign-in and verify app return

1. Apply the database migration and roll out the API, then the web app,
   before distributing new clients. For hosted Bubsie, use the Deploy
   workflow after CD. Test in staging first using that environment’s own
   settings. Leave production signers off unrelated hosts.
2. On the production web service set `BUBSIE_WEB_APPLE_TEAM_ID` and
   `BUBSIE_WEB_ANDROID_CERTIFICATE_SHA256`. Each SHA-256 fingerprint is 32
   colon-separated hex bytes. Separate multiple fingerprints with commas.
   Set `BUBSIE_API_ANDROID_CERTIFICATE_SHA256` to the same list on the API
   for Android passkeys. Check `BUBSIE_API_WEB_URL` and restart the services.
3. Export the two expected web settings locally and run
   `pnpm rune:check-links`. It checks the public
   [Apple](https://bubsie.app/.well-known/apple-app-site-association) and
   [Android](https://bubsie.app/.well-known/assetlinks.json) files over HTTPS,
   checks for redirects and verifies both signing identities. A passing
   check proves the server declarations. Verify OS routing separately.
4. Check delivery to real test inboxes, including spam filtering and mail
   provider link rewriting. Tap **Open Bubsie and sign in** from Mail and
   Gmail with each store-installed app closed, then open. Check the
   correct account opens. Apple caches associations, so allow for
   [propagation](https://developer.apple.com/documentation/technotes/tn3155-debugging-universal-links)
   and test a fresh install after configuration.
5. Open a fresh native link in a browser. Confirm the browser leaves the
   request usable. Close and relaunch the app, enter the code, then check
   that the link no longer works. Repeat with a web-requested email and
   confirm it stays in the browser. Exercise passkeys separately on both
   signed apps.

## Review access

**Arrange review access before submission.** A saved email link or code
expires in 15 minutes. Apple asks for an active demo account or a fully
featured demo mode. [Google requires reusable, location-independent access](https://support.google.com/googleplay/android-developer/answer/15748846?hl=en)
without a one-time code or help from the team.

A practical option is an isolated, fully functional review installation
with a fictional family and reusable reviewer credentials. Reviewers can
select it from **Advanced → Server URL → Save server**. The installation
still needs a reusable sign-in method. The regular Bubsie server only
offers passwordless sign-in. Keep production authentication unchanged.
Keep the review installation available, isolate its database, disable
outbound mail to real recipients and make the sample data resettable.
Test the instructions from a clean phone, including account deletion and
a second sign-in. Provide instructions in English. Put credentials only
in each store’s private review fields, **App Review Information** on Apple
and **App access** on Google Play. Include a working review contact and a
short walkthrough of the log, charts, sharing and optional station mode.

## 4. Complete the listings and privacy forms

| Item    | App Store                                                                                                                                                                | Google Play                                                                                                                                             |
| ------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Listing | Subtitle, keywords, copyright and support URL                                                                                                                            | Short description and support email                                                                                                                     |
| Artwork | [iPhone and 13-inch iPad screenshots](https://developer.apple.com/help/app-store-connect/reference/app-information/screenshot-specifications/) and the icon in the build | [512 × 512 icon, 1024 × 500 feature graphic and at least two screenshots](https://support.google.com/googleplay/android-developer/answer/9866151?hl=en) |
| Forms   | App Privacy, age rating and export compliance                                                                                                                            | Data safety, content rating, target audience, ads, App access and Health apps                                                                           |

- Select a category and write for **adult caregivers**. Show a shared log,
  a running timer, weekly history and growth with fictional records.
  Use opaque PNG or JPEG screenshots. The [public policy page](https://bubsie.app/privacy)
  has a **Contact support** link to `accounts@hellotimber.com`. Confirm the
  mailbox is monitored and the [support URL](https://developer.apple.com/help/app-store-connect/reference/app-information/platform-version-information/)
  contains all contact details required in the chosen countries.
- Reconcile [App Privacy](https://developer.apple.com/app-store/app-privacy-details/),
  [Data safety](https://support.google.com/googleplay/android-developer/answer/10787469?hl=en)
  and [the privacy manifest](ios/PrivacyInfo.xcprivacy) with the actual
  release. Review caregiver email, names and IDs, baby profiles, care and
  growth records, free text, device identifiers, diagnostics, mail and
  hosting providers, backups and retention. Confirm encryption claims
  account for optional self-hosted HTTP servers. Verify export answers
  against the shipped libraries.
- Check [privacy](https://bubsie.app/privacy) and
  [account deletion](https://bubsie.app/account/delete) while signed out.
  Supply the deletion URL to Play. Test **Settings → Account → Delete
  account** with disposable data and verify the separate eight-digit
  deletion code, confirmation and revocation on another device.
- Complete Google’s [Health apps declaration](https://support.google.com/googleplay/android-developer/answer/14738291?hl=en)
  for actual sleep, feeding and growth features. Avoid diagnostic claims.
  Include the disclaimer and professional-care reminder required by
  [Google’s health policy](https://support.google.com/googleplay/android-developer/answer/16679511?hl=en).

### Suggested listing copy

**Name** — Bubsie

**Apple subtitle** — Baby care, shared

**Apple keywords** — newborn,feeding,breastfeeding,bottle,sleep,nap,diaper,pumping,growth,timer,log,tracker

**Play short description** — Log feeds, sleep, diapers and growth together, even when you’re offline.

**Description**

Keep one baby care log with everyone who helps. See when your baby last
ate, slept or had a diaper change. Start a timer on one phone and finish
it on another. Record pumping sessions, follow growth and look back at
the week. Log care offline and sync when you reconnect.

Bubsie is not a medical device and does not diagnose, treat, cure or
prevent any medical condition. Consult a healthcare professional for
medical advice, diagnosis or treatment.

## 5. Release

Run the [TestFlight checklist](ios/TestFlight.md) and the same flows on Play
internal testing, including offline sync, family invitations, lock-screen
privacy and deletion. Resolve crash reports and Play pre-launch issues.
Verify both review logins again, submit the reviewed builds and choose
manual release if the launches need to coincide. Check the public listings,
install from each store and repeat email sign-in and a shared log sync.
