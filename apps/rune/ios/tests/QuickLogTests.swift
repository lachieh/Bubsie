import AppIntents
import Foundation

// Run Actions.swift on Mac Catalyst without opening Bubsie or using the app group.
@MainActor enum SharedControls {
  static var commands = ["scope": "family-a"]
}

@MainActor enum UIApplication {
  static var isProtectedDataAvailable = true
  static var shared: Self.Type { Self.self }
  static let openSettingsURLString = "app-settings:"
  static func open(_ url: URL) async {}
}

enum HomeStore {
  static func publish(_ data: Any?, scope: String?) {}
}

struct Activities {
  static let shared = Activities()
  func receive(_ text: String) {}
}

func bubsie_register_settings(_ open: () -> Void) {}
func bubsie_reminders_allowed(_ allowed: Bool) {}
func bubsie_register(_ receive: (UInt64, UnsafePointer<CChar>?) -> Void) {}
func bubsie_cancel(_ id: UInt64) {}

@MainActor func bubsie_action(_ id: UInt64, _ command: String, _ value: String) {
  QuickLogTests.calls.append([command, value])
  Journal.finish(id, QuickLogTests.reply)
}

@MainActor func bubsie_voice(
  _ id: UInt64, _ command: String, _ value: String, allowed: (UInt64) -> Bool
) {
  precondition(allowed(id))
  QuickLogTests.calls.append([command, value])
  Journal.finish(id, #"{"spoken":"\#(QuickLogTests.reply)"}"#)
  precondition(!allowed(id))
  Journal.finish(id, "Duplicate")
}

@MainActor func bubsie_poll_background(_ wake: () -> Void) {
  QuickLogTests.wakes += 1
}

@main @MainActor struct QuickLogTests {
  static var wakes = 0
  static var calls: [[String]] = []
  static var reply = "Saved locally."

  static func main() async throws {
    try checkReminders()
    precondition(QuickLog.authenticationPolicy == .requiresLocalDeviceAuthentication)
    let menu = QuickLog()
    precondition(menu.action == nil)
    do {
      _ = try await menu.run { throw CancellationError() }
      preconditionFailure("Cancelling the menu should cancel the intent")
    } catch is CancellationError {}
    let changed = try await menu.run {
      SharedControls.commands["scope"] = "family-b"
      return .startSleep
    }
    precondition(changed.contains("Bubsie") && calls.isEmpty)

    let expected: [QuickLogAction: [String]] = [
      .startSleep: ["family-b/sleep", ""], .finishSleep: ["family-b/finishSleep", ""],
      .wetDiaper: ["family-b/diaper", "wet"], .feedLeft: ["family-b/breast", "left"],
      .feedRight: ["family-b/breast", "right"], .startPump: ["family-b/pump", ""],
    ]
    for action in QuickLogAction.allCases {
      calls = []
      let favorite = QuickLog()
      favorite.action = action
      let result: some ProvidesDialog & ReturnsValue<String> = try await favorite.perform()
      precondition(result.value == reply)
      precondition(calls == [expected[action]!])
    }

    calls = []
    let repeated = try await menu.run { .wetDiaper }
    precondition(repeated != reply && calls.isEmpty)
    SharedControls.commands["scope"] = "family-c"
    let logged = try await menu.run {
      let overlapping = try await menu.run { .wetDiaper }
      precondition(overlapping != reply && calls.isEmpty)
      return .wetDiaper
    }
    precondition(logged == reply && calls == [["family-c/diaper", "wet"]])

    precondition(wakes == QuickLogAction.allCases.count + 1)
    calls = []
    UIApplication.isProtectedDataAvailable = false
    let blocked = await Journal.run("widget", "family-c/home/sleep", inBackground: true)
    precondition(blocked.contains("Unlock") && calls.isEmpty)
    do {
      _ = try await StartSleep().perform()
      preconditionFailure("A locked iPhone should not start sleep")
    } catch {
      precondition(calls.isEmpty)
    }
    UIApplication.isProtectedDataAvailable = true
    let loggedFromHome = await Journal.run("widget", "family-c/home/sleep", inBackground: true)
    precondition(loggedFromHome == reply && calls == [["widget", "family-c/home/sleep"]])
    precondition(wakes == QuickLogAction.allCases.count + 2)
    calls = []
    SharedControls.commands = [:]
    let signedOut = try await menu.run { .wetDiaper }
    precondition(signedOut.contains("Bubsie") && calls.isEmpty)
    print("Quick log tests passed")
  }
}
