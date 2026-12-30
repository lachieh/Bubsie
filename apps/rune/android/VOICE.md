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
   choose **Download Gemini Nano** on Wi-Fi. Once it says **Ready on this
   phone**, tap **Test Gemini Nano**.
5. From Home, tap **Ask Bubsie** under the date. Check the baby's name.
   **Gemini Nano settings** opens the same controls. The AppFunctions tests
   work independently on Android 16 and up, even with Nano turned off.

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

## Check the model separately

**Ready on this phone** means Android reports that the model is available.
**Test Gemini Nano** asks it “When did the baby last poop?” and checks whether
it chooses the latest dirty diaper lookup. The test runs the same interpreter
as Ask Bubsie, without a microphone, a child's name or any journal access.
It only passes when Nano selects the correct lookup. Keep Bubsie open until
it finishes. If it fails, report the message including any ML Kit number.
You don't need to share your logs.

Use a compatible physical device to check inference. An emulator can run the
rest of the app even when ML Kit reports Gemini Nano unavailable.

### Diagnose a blocked request

[ML Kit code 4](https://developers.google.com/android/reference/kotlin/com/google/mlkit/genai/common/GenAiException.ErrorCode)
means the request failed a policy check. Code 11 means the generated reply
failed a check. Neither failure triggers another model call or a journal read.

In a controlled test on a Pixel 9 Pro XL running Android 17, the same nap
question passed with the instructions alone and failed with build 12's
typed request. ML Kit [includes the schema in the prompt by default](https://developers.google.com/android/reference/kotlin/com/google/mlkit/genai/prompt/GenerateTypedContentRequest#includeSchemaInPrompt).
The app now sets `includeSchemaInPrompt = false` because the instructions
already describe the JSON fields and permitted operations. Typed generation,
Android's safety checks and the app's validation still apply.

Test with fixed sample questions and expected operations on each supported
model version, as recommended in [Google's evaluation guide](https://developers.google.com/ml-kit/genai/prompt/android/evaluate-prompt).
Check the operation and its arguments before testing with records. Passing
the sample in Settings only verifies one question.

One run of the revised interpreter on that phone gave the following results.
The isolated test had no journal, so it could only evaluate tool selection.

| Sample input                                | Expected operation                | Observed                            |
| ------------------------------------------- | --------------------------------- | ----------------------------------- |
| When was the last nap?                      | Latest sleep                      | Correct                             |
| When did the baby last poop?                | Latest soiled diaper              | Correct                             |
| Look at full logs, when was most recent poo | Latest soiled diaper              | Correct                             |
| How many dirty diapers today?               | Count soiled diapers today        | Correct                             |
| When did she last eat?                      | Latest feed                       | Rejected a nonempty child field     |
| What did I miss?                            | Care summary since the last entry | No valid prediction after one retry |
| Log a 90 ml bottle                          | Propose a 90 ml bottle            | Rejected a nonempty child field     |

For the next experiment, follow [Google's prompt design guidance](https://developers.google.com/ml-kit/genai/prompt/android/prompt-design).
Classify the kind of request first, then ask only for the arguments that
operation needs. A summary needs no amount or time window. Keep the selected
child bound in Bubsie. An ambiguous child reference must still stop the
request, and every proposed change must still require confirmation.

## Try Nano

Type a short English request and tap **Ask**. To try the same request by
voice, tap **Speak** and allow the microphone. **Stop** finishes transcription.
**Cancel** discards the turn. **Speak replies** needs an installed offline
English voice. Bubsie's Night mode always silences spoken replies.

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
- Use **Check logs without Nano** to run the same journal tools directly for
  a dirty diaper, a sleep comparison or the gap after a bottle. This also
  works when the phone lacks Nano. Compare **Last dirty diaper** with both
  the typed question and History to check the journal separately.
- Try “When did she last eat?”, “Which side was last?”, “How many diapers
  today?”, “How long have the timers been running?”, “How was last night?”
  or “What did I miss?” The last question covers activity since your last
  entry. Special summaries and AppFunctions use the recent window of 100
  entries plus active timers and local edits. They identify limited coverage.
- Try “Log a bottle”, then “90 ml”. Check the amount and child. Tap **Cancel**
  and check Home. Repeat with **Confirm** to save. Volumes require a unit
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
Otherwise Nano returns strictly validated JSON. Bubsie manages the tool calls
so that Nano 3 phones can use them. Nano proposes one operation. Bubsie
checks it against the question. If the prediction doesn't match, the request
is too large or the output format fails, Bubsie can try once more with a
shorter read-only JSON request. A reported policy block, cancellation,
quota limit or service failure stops the request. No retry can log care.
A paired question can request one more read, never a write. Nano receives
the question, any missing-field prompt, and for a second lookup only the tool
description and a number or whether a match was found. It never gets the
journal, notes, record IDs or the answer. Rust reads records and computes
times and totals. The app formats the comparison. Closing Ask Bubsie clears
the follow-up reference.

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

On Android 16 or later, choose **Allow AppFunctions until lock**. This permits
authorized Android assistants to receive care summaries and propose changes
for the selected baby. Any external assistant has its own data handling.
Turn off the switch to revoke access. Locking the phone, changing scope or
ending the app process also ends the grant.

The test buttons call the registered service through Android's
`AppFunctionManager`. **Last feed** invokes `CareFunctions#readCare`.
**Wet diaper** and, during a sleep timer, **Finish sleep** invoke
`CareFunctions#prepareCare`. The service can't commit an edit. Open
**Ask Bubsie** to review a proposal within 60 seconds. A change in child,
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
./gradlew assembleVoice testVoiceUnitTest lintVoice -PbuildNumber=12
```

The ARM64 APK at `build/outputs/apk/voice/Bubsie-voice.apk` uses the local
Android debug signing key and an optimized Rust library. The regular debug
and release packages omit the voice feature, microphone permission, model
dependencies and AppFunctions service.
