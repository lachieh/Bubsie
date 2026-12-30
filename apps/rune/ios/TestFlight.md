# Bubsie for TestFlight

Use the [signing and upload steps](../README.md#testflight) to send a build
to App Store Connect. The following text is ready to adapt for the English
beta listing.

## Beta app description

Bubsie is a shared baby care log. Record feeds, sleep, diapers and pumping
sessions, check growth charts and see the week at a glance. Caregivers can
start a timer on one device and finish it on another. You can log care
offline and sync when you reconnect.

## What to test

Please use fictional names and measurements during this beta.

If you run your own Bubsie server, open **Advanced** on the sign-in screen.
Enter its web address, tap **Save server**, then close and reopen Bubsie
before signing in. Check that the address is still there. To switch back
after testing, sign out and tap **Advanced → Use default**.

1. Choose **Continue with email**. Tap **Open Bubsie and sign in** in the
   email on your iPhone. If it opens in a browser, return to Bubsie and
   enter the six-digit code. On a second sign-in, close Bubsie while you
   check your inbox, reopen it and try entering the code directly. Create
   a family and add a baby.
2. Log a diaper and tap **Undo**. Start a sleep timer, close and reopen the
   app, then stop it. Check the time in **History**.
3. Go offline, log another diaper and reopen the app. Reconnect and check
   that the entry appears exactly once.
4. Try recording a pumping session and adding a measurement in **Growth**.
   If you have a second device, try finishing a timer there.
5. Open **Settings → About Bubsie → Privacy policy**. With a disposable test
   account, choose **Settings → Account → Delete account**, enter the code from your email and tap
   **Review deletion**. Try **Cancel** first. Confirm only if you want to
   permanently delete the account and its entries.

Send feedback through TestFlight. Include your device model, iOS version
and what happened just before the issue. Omit personal details, sign-in
links, sign-in codes, pairing codes and deletion codes from reports and screenshots.

## Beta App Review notes

Bubsie uses passwordless sign-in. Enter the review email address and tap
**Continue with email**. From the review inbox, tap **Open Bubsie and sign in**
or enter the six-digit code in the app and tap **Sign in**. The link and
code work once within 15 minutes. If the link opens a browser, close the
page and use the code in Bubsie.

For a new account, choose **Let’s get started**, enter a fictional name,
choose a **Birthday** and tap **Start tracking**. On **Home**, tap
**Diaper** to create an entry. Tap its row under **Last 24 Hours**, select
**Soiled** in the **Edit entry** sheet and tap **Save**. A second device
is optional. To try station mode on the same device, open
**Settings → Stations** and select **Use this device as a station**.

The privacy policy is available before sign-in and in
**Settings → About Bubsie**. To delete the review account, open
**Settings → Account → Delete account** and
request a code. Enter the eight digits sent to the review mailbox within
15 minutes. Tap **Review deletion** and then **Permanently delete account**.
Signing in again by email will create a new, empty account.

## Before inviting external testers

- Review the [policy text](../../web/src/lib/privacy.json) with the
  organization. Confirm the operator’s identity, service providers,
  support mailbox, backup and log retention, and App Privacy answers.
  Compare the answers with [PrivacyInfo.xcprivacy](PrivacyInfo.xcprivacy).
- Deploy the web app and API with its migration. Check
  [the policy](https://bubsie.app/privacy) and
  [account deletion](https://bubsie.app/account/delete) over HTTPS
  without signing in. Use the URLs on the selected server for a custom
  build. Verify that a disposable account receives both types of email
  and that confirmation removes it.
- Enter a monitored feedback email and a review contact’s name, phone and
  email in App Store Connect. Enter the verified privacy policy URL.
- Provide Apple a working demo account and access to its dedicated review
  inbox, or use the [review environment](../STORE-LAUNCH.md#review-access)
  once available. Adapt the instructions above to the access provided. Validate it
  with a fresh install using a dedicated test account and fictional data.
  Supply any private access information only in App Store Connect. A saved
  magic link will expire before review.
- Create an internal group, then an external group. Add the processed
  build, enter **What to Test** and submit the first build for review.
- Once Apple approves the build, choose **Create Public Link** in the
  external group. Open it outside the team account and verify that
  TestFlight offers the intended build to an eligible device.

See [Apple’s guide to external testing](https://developer.apple.com/help/app-store-connect/test-a-beta-version/invite-external-testers/).

## Retrieve or enable a public link

With a team API key configured as in the [upload instructions](../README.md#testflight),
run the following from the repository root. Replace the version, build
number and group name with the values in App Store Connect.

```sh
pnpm rune:testflight-link --version 0.1.0 --build-number 2 --group "Public beta"
```

This reads the invitation Apple issued for the external group containing
that build. If the link is disabled, add `--enable` to open the group to
anyone with the link who meets its tester criteria. The command preserves
existing tester limits. A link applies to the entire group, so check its
builds and audience first. Apple must have cleared the build for external
testing. Review submissions and invitations by email stay in App Store
Connect.
