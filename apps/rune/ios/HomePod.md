# Siri on HomePod

HomePod runs a Siri shortcut on the recognized caregiver’s iPhone. Bubsie
uses Apple’s App Intents and the same journal as the phone app. There is
no HomePod installation, extra server or Bubsie voice service.

**Anyone in earshot may hear the child’s name and care details.** Only
enable personal requests on speakers where that’s appropriate. The iPhone
must be unlocked. Apple may ask you to authenticate on the phone or
decline the request. Keep those protections in place.

## Set up each caregiver

1. Install the signed iOS app, sign in on the right server, select a baby
   and let the logs load. Shortcuts follow **the current selection on that
   iPhone**, even if you give a shortcut a child’s name.
2. Follow [Apple’s voice recognition setup](https://support.apple.com/en-us/108397).
   Use your own Apple Account and Home membership. Keep the iPhone and HomePod
   updated, on the same Wi-Fi and using the same Siri language.
3. In Home → Home Settings → People → your name, turn on **Recognize My Voice**.
   Choose **Personal Requests** (called **Personal Content** in
   [newer Home settings](https://support.apple.com/guide/homepod/add-and-manage-profiles-r245688v9hlx/homepod))
   for each trusted speaker. Use the same setting to turn it off.
4. In Shortcuts on iPhone, create a shortcut, add Bubsie → **Ask about care**,
   choose **When was the last feed**, and name it “Feed check”. Run it on
   iPhone first. Then say “Siri, Feed check” to HomePod. To log a wet diaper,
   save **Log a diaper** with **Wet** selected as “Record wet diaper”.
   Preselect values if Siri can’t resolve a follow-up question on the speaker.

## Things to try

Siri can also match Bubsie’s App Shortcut phrases. Try “Ask Bubsie what
happened overnight”, “How many diapers today in Bubsie”, “Log a wet diaper
in Bubsie”, “Start sleep in Bubsie” and “Finish sleep in Bubsie”. Recognition
varies by OS, language and region. If a phrase isn’t recognized, use the
[saved shortcut’s exact name](https://support.apple.com/guide/shortcuts/run-shortcuts-with-siri-apd07c25bb38/ios).

Answers use the iPhone’s time zone, volume preference, recent history
(up to 100 server entries) and pending changes. Questions and starting a
timer require a refresh. If the server is unreachable, the phone can still
save a diaper, bottle or pumped amount for a previously verified selection
and control a timer started locally that hasn’t synced. Siri itself may
need a connection. A successful log means it’s saved on the phone. Open
Bubsie to check sync or resolve a conflict. Bubsie checks for matching
quick logs and side switches from the last ten seconds. If Siri is
interrupted or asks you to continue on iPhone, check the log before repeating.

## Verify with a physical HomePod

Use a test family with two children and a distinctive sample feed. Ask
“Who am I?” first. With Bubsie backgrounded, check the spoken feed time and
amount, then record a diaper and start and finish sleep. Confirm exactly one
entry per action for the selected child. Repeat after restarting the iPhone
and unlocking it once, before opening Bubsie. Also try opening the app while
a command is running.

Lock the iPhone and decline any authentication. Expect no care details or
save. Repeat with personal requests disabled. After switching children, verify
the new selection. Change the selection during a slow read and check that
the old request doesn’t follow it. Try signing out, an archived child, a
different server and a rejected amount. None should report a successful
write for the old request. With only the test server offline, check the
pending log on the phone, then reconnect and confirm it syncs once.

## Host integration

Authenticated intents running **in the app process** can opt into
`Journal.run("widget", command, inBackground: true)` for a scoped widget
command. The caller must require authentication and check the result.
Only the app opens the journal. The main actor drives Rune from worker wakes
until a window takes ownership of that same state. iOS decides how long the
process can run. The ten-second deadline cancels unhandled requests and
can’t undo a committed write. Siri uses a separate success result so a
rejection stops the shortcut. Live Activities may only appear once Bubsie
is foregrounded.
