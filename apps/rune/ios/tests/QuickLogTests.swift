import AppIntents
import Foundation

// Run Actions.swift on Mac Catalyst without opening Bubsie or using the app group.
@MainActor enum SharedControls {
  static var commands = ["scope": "family-a"]
}

struct Activities {
  static let shared = Activities()
  func receive(_ text: String) {}
}

func bubsie_register_settings(_ open: () -> Void) {}
func bubsie_register(_ receive: (UInt64, UnsafePointer<CChar>?) -> Void) {}
func bubsie_cancel(_ id: UInt64) {}

@MainActor func bubsie_action(_ id: UInt64, _ command: String, _ value: String) {
  QuickLogTests.calls.append([command, value])
  Journal.pending.removeValue(forKey: id)!.resume(returning: QuickLogTests.reply)
}

@main @MainActor struct QuickLogTests {
  static var calls: [[String]] = []
  static var reply = "Saved locally."

  static func main() async throws {
    precondition(QuickLog.authenticationPolicy == .requiresAuthentication)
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

    SharedControls.commands = [:]
    reply = "Sign in to Bubsie first."
    let signedOut = try await menu.run { .wetDiaper }
    precondition(signedOut == reply && calls.last == ["/diaper", "wet"])
    print("Quick log tests passed")
  }
}
