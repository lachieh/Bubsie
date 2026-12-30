# Test Ask Bubsie on Android

**Use a test family.** Bubsie Voice installs alongside Bubsie and has separate
local storage. Actions you confirm write to the selected child's real journal
and sync to the configured server. Other caregivers can see those changes.

## Set up a Pixel 9 Pro XL

1. Update Android, Google Play system components and Android AICore. Use
   Android 16 (API 36) or newer to try both paths. The APK and ML Kit Prompt
   API support API 26 and up. On-device speech input needs Android 12 (API 31)
   and a compatible English recognizer. [Google lists the Pixel 9 Pro XL for
   Gemini Nano 3](https://developers.google.com/ml-kit/genai). Availability
   depends on the phone's AICore configuration and downloaded model.
2. Open the APK from Files. Allow installation from that source if prompted.
   Open **Bubsie Voice** (`app.bubsie.mobile.voice`). For self-hosting, choose
   **Advanced → Server URL → Save server** before signing in. The default is
   `https://bubsie.app`.
3. Choose **Send magic link**. Copy the email link before opening it, paste
   it into **Sign-in or invitation link** in Bubsie Voice and tap **Continue**.
   The normal app's verified links and passkey associations may not cover this
   test package and certificate. Create or select a baby and let the logs load.
4. Open **Settings → This device → Gemini Nano**. If the phone needs files,
   choose **Download Gemini Nano** on Wi-Fi. Wait for **Ready on this phone**.
5. Tap the microphone at the top left of any main tab to open
   **Ask Bubsie**. Check the baby's name.
   Tap **Speak** or type and tap **Ask**. Open **Quick answers** for direct
   journal lookups. **Settings** contains spoken replies, connected app access
   and a shortcut to **Gemini Nano settings**.

## Turn voice off

Turn off **Settings → This device → Ask Bubsie**. This removes the
microphone and the **Gemini Nano** row, closes Bubsie's connection to Nano
and ends connected app access. Bubsie then refuses any voice request that
was already running. **Night mode** stays in the same place.

The switch belongs to the phone. It stays off after a restart, sign-out or
a change of account. Turning it back on restores your Gemini Nano choice.
Connected apps stay off until you allow them again.

Android keeps the microphone permission you granted. To remove it, open
Android's **App info → Permissions** for Bubsie Voice. Android may also
finish a model download it has already started, because it shares the model
across apps.

## Manage Gemini Nano

[Android AICore shares the base model across apps](https://developers.google.com/ml-kit/genai).
Bubsie checks for compatible files before offering a download and checks
again when you tap the button. The phone may still need a different version
or additional files. Bubsie doesn't bundle a model or keep its own copy.

The progress bar shows bytes and a percentage when Android reports the
total. If Android is already downloading the model for another app, Bubsie
shows activity and checks for completion. You can close Settings and reopen
it during a download. If a download fails, address the issue and tap
**Check again**.

Turn off **Use Gemini Nano in Bubsie** to stop this app using the model.
The switch stays off across launches. Android controls the shared files and
[ML Kit](https://developers.google.com/android/reference/kotlin/com/google/mlkit/genai/prompt/GenerativeModel)
doesn't let Bubsie delete them. To check your phone's removal options, tap
**Manage AICore storage** and look for **Storage & cache** if Android opens
the app info screen. If **Open AICore** is available, check its **Settings →
Manage AI models** screen. Some phones have no per-model removal option.
Clearing all AICore data can affect other apps.

## Evaluate interpretation

Use a compatible physical phone to check inference. **Ready on this phone**
means Android reports the model is available. Emulators can test the UI and
journal without running Nano. The seven examples below are also covered in
`NanoRequestTest` with known model outputs. Those unit tests verify the
app's validation and dispatch.

One run on a Pixel 9 Pro XL with Android 17 used a separate foreground
instrumentation app with ML Kit and the same staged interpreter. The app
had no microphone, account, network permission or journal. All seven requests
chose the expected operation and arguments on the first attempt, with two
model calls apiece. The last row stopped at the proposal. This checks tool
selection only. Verify the actual answers against a test journal.

| Sample input                                | Expected operation                |
| ------------------------------------------- | --------------------------------- |
| When was the last nap?                      | Latest sleep                      |
| When did the baby last poop?                | Latest soiled diaper              |
| Look at full logs, when was most recent poo | Latest soiled diaper              |
| How many dirty diapers today?               | Count soiled diapers today        |
| When did she last eat?                      | Latest feed                       |
| What did I miss?                            | Care summary since the last entry |
| Log a 90 ml bottle                          | Propose a 90 ml bottle            |

### Diagnose a blocked request

The app shows recovery advice. For local troubleshooting, filter Android
logs with `adb logcat -s BubsieVoice:W`. The app logs numeric error codes
without names, transcripts, SDK messages, predictions or records.
[ML Kit code 4](https://developers.google.com/android/reference/kotlin/com/google/mlkit/genai/common/GenAiException.ErrorCode)
indicates that Android blocked a request. Code 11 indicates it blocked a
reply. Neither triggers another attempt.

On that Pixel, the same nap question passed with the instructions alone
and failed with build 12's typed request. ML Kit
[includes the schema in the prompt by default](https://developers.google.com/android/reference/kotlin/com/google/mlkit/genai/prompt/GenerateTypedContentRequest#includeSchemaInPrompt).
Setting `includeSchemaInPrompt = false` stopped those blocks while keeping
typed constraints and Android safety checks. The single large schema still
failed three of the seven samples. The current interpreter classifies the
request first, then uses a smaller schema for that category. See Google's
[prompt design](https://developers.google.com/ml-kit/genai/prompt/android/prompt-design)
and [evaluation](https://developers.google.com/ml-kit/genai/prompt/android/evaluate-prompt)
guides.

## Try Nano

Type a short English request and tap **Ask**. To try the same request by
voice, tap **Speak** and allow the microphone. **Stop** finishes transcription.
**Cancel** discards the turn. **Ask Bubsie → Settings → Speak replies** needs
an installed offline English voice. To silence replies, chimes and alerts,
open **Settings** at the top right of a main tab and turn on **Night mode**
under **This device**.

- Check the name under **Ask Bubsie**. If the selected baby is Robin, try
  “When did Robin last poop?” Bubsie replaces the selected baby's full
  display name with “the baby” on this phone before asking Nano. A name
  can't switch children. If the name matches another baby in the profile,
  check the selection and ask without a name. Leave names out of changes.
- Ask “Look at full logs, when was most recent poo?” Mixed diapers count
  as dirty. Compare the result with History. Within two minutes, in the same
  dialog, ask “When did she last poo before that?”
- Ask “How many times has she pooed in the last three days?”, “How long
  after her last bottle did she fall asleep?” or “Has she slept more today
  than yesterday?” The gap uses the end of the bottle and the start of the
  first sleep after it. An instantaneous bottle uses its logged time.
- Use **Quick answers** to run the same journal tools directly for
  a dirty diaper, a sleep comparison or the gap after a bottle. This also
  works when the phone lacks Nano. Compare **Last dirty diaper** with both
  the typed question and History to check the journal separately.
- Try “When did she last eat?”, “Which side was last?”, “How many diapers
  today?”, “How long have the timers been running?”, “How was last night?”
  or “What did I miss?” The last question covers activity since your last
  entry. Special summaries and AppFunctions use the recent window of 100
  entries plus active timers and local edits. They identify limited coverage.
- Try “Log a bottle”, then “90 ml”. Check the amount and child. Tap **Cancel**
  and check Home. Repeat with **Save** to log the bottle. Volumes require a unit
  and must convert to 1–2,000 whole ml. Ounces are US fluid ounces.
- Start **Sleep** on Home and allow it to sync. Ask “She just woke up.
  How long was that nap?” Review the single finish action. After confirmation
  the receipt uses the saved interval. A paused sleep keeps its pause time.
- Also try logging a wet, soiled or mixed diaper, starting sleep, nursing
  left or right, switching sides, starting a pump, finishing a feed or pump,
  or logging pumped milk. Ask for one action at a time. Leave out names and
  backdated times. Check every proposal because the model can misinterpret
  a request.

The [ML Kit Prompt API](https://developers.google.com/ml-kit/genai/prompt/android)
uses the stable model and typed output when AICore advertises that capability.
Otherwise the app validates plain JSON against the same fields. Each normal
turn uses a category and one focused extraction for a lookup, summary, new
entry or timer. A missing detail can complete only the pending action.
Nano can flag a different child but has no field for naming or choosing one.
Bubsie validates every operation before using it. An inconsistent read or
a recoverable format error allows one read-only repair in plain JSON. An
explicit unknown, reported policy block, cancellation, quota limit or service
failure stops the request. A retry cannot produce a write.

A paired question can request one more read. Nano gets the normalized
question and, when needed, the previous subject or missing-field prompt.
A second lookup receives the first operation and a number or whether a match
was found. Nano never gets the journal, notes, record IDs or the answer.
Rust reads records and computes times and totals. The app formats the
comparison. Closing Ask Bubsie clears the follow-up reference.

Lookups support dirty, wet or all diapers, feeds, bottles (including formula),
nursing, sleep and pumping. A full-history search expands by category until
it can prove the result. If 16,384 entries in that category still cannot
establish the answer, it asks for a shorter period. Counts use start times.
Sleep totals include overlapping intervals once, clipped to the period.
Today and yesterday use the phone's local midnight. Rolling periods support
1–31 days or 1–168 hours. A paired search for the next event can look back
90 days. Each request verifies access to the selected child and overlays
pending local changes. A timeout or failed history query gives an error.

Bubsie doesn't retain audio or transcripts, send them to the server or fall back to
cloud inference. A network connection to Bubsie is required to refresh access
and records. A save receipt means the phone saved the change locally. Check
the journal before retrying if a request times out or sync fails.

On older servers without shared pauses, Bubsie Voice syncs the end of the
timed segment and keeps the paused state on this phone. Other caregivers
see the completed segment. This also applies to pauses queued by build 4.
Servers with shared timers keep the pause visible to all caregivers.

## Try Android AppFunctions without Gemini access

On Android 16 or later, open **Ask Bubsie → Settings** and choose
**Allow connected apps**. This permits authorized Android assistants to
receive care summaries and propose changes
for the selected baby. Any external assistant has its own data handling.
Clear the checkbox to revoke access. Locking the phone, changing scope or
ending the app process also ends the grant.

Go back to **Quick answers**. The actions under **Via connected apps** call
the registered service through Android's `AppFunctionManager`.
**Last feed** invokes `CareFunctions#readCare`.
**Log a wet diaper** and, during a sleep timer, **Finish sleep** invoke
`CareFunctions#prepareCare`. The service can't commit an edit.
Review the proposal in **Ask Bubsie** within 60 seconds.
Choose **Cancel** to leave the log alone or **Save** to confirm. A change in child,
account, server, family or relevant timer invalidates the proposal. If
registration is still pending after installation, wait and try again.

Discovery in the Gemini app requires separate [Google Connected Apps
access](https://developer.android.com/ai/appfunctions/create-manage-connected-apps)
and a matching Play build and testers. Sideloading this package tests the
local paths independently.

## Build

Follow the [Android prerequisites](../README.md#building-for-android) and run
these commands from the repository root.

```sh
cd apps/rune/android
./gradlew assembleVoice testVoiceUnitTest lintVoice -PbuildNumber=15
```

The ARM64 APK at `build/outputs/apk/voice/Bubsie-voice.apk` uses the local
Android debug signing key and an optimized Rust library. The regular debug
and release packages omit the voice feature, microphone permission, model
dependencies and AppFunctions service.
