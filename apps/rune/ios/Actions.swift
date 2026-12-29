import AppIntents
import Foundation
import UIKit

@_cdecl("install_shortcuts")
func installShortcuts() {
  bubsie_register { id, pointer in
    guard let pointer else { return }
    let text = String(cString: pointer)
    Task { @MainActor in
      if id == 0 {
        if #available(iOS 17, *) { Activities.shared.receive(text) }
      } else {
        Journal.pending.removeValue(forKey: id)?.resume(returning: text)
      }
    }
  }
}

@MainActor enum Journal {
  static var pending: [UInt64: CheckedContinuation<String, Never>] = [:]
  static var sequence: UInt64 = 0

  static func run(_ action: String, _ value: String = "") async -> String {
    sequence += 1
    let id = sequence
    return await withCheckedContinuation { continuation in
      pending[id] = continuation
      bubsie_action(id, action, value)
      Task { @MainActor in
        try? await Task.sleep(for: .seconds(10))
        guard let waiting = pending.removeValue(forKey: id) else { return }
        bubsie_cancel(id)
        waiting.resume(returning: "Check Bubsie before retrying. The action timed out.")
      }
    }
  }
}

enum BreastSide: String, AppEnum {
  case left, right
  static let typeDisplayRepresentation: TypeDisplayRepresentation = "Breastfeeding side"
  static let caseDisplayRepresentations: [Self: DisplayRepresentation] = [
    .left: "Left", .right: "Right",
  ]
}
enum DiaperType: String, AppEnum {
  case wet, soiled, both
  static let typeDisplayRepresentation: TypeDisplayRepresentation = "Diaper type"
  static let caseDisplayRepresentations: [Self: DisplayRepresentation] = [
    .wet: "Wet", .soiled: "Soiled", .both: "Wet and soiled",
  ]
}
enum Question: String, AppEnum {
  case lastFeed, lastSide, elapsed, diapers, missed
  static let typeDisplayRepresentation: TypeDisplayRepresentation = "Care question"
  static let caseDisplayRepresentations: [Self: DisplayRepresentation] = [
    .lastFeed: "When was the last feed", .lastSide: "Which side was last",
    .elapsed: "How long have the timers been running", .diapers: "How many diapers today",
    .missed: "What did I miss",
  ]
}

struct StartSleep: AppIntent {
  static let title: LocalizedStringResource = "Start sleep"
  static let openAppWhenRun = true
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresAuthentication

  func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
    let answer = await Journal.run("sleep")
    return .result(value: answer, dialog: "\(answer)")
  }
}

struct FinishSleep: AppIntent {
  static let title: LocalizedStringResource = "Finish sleep"
  static let openAppWhenRun = true
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresAuthentication

  func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
    let answer = await Journal.run("finishSleep")
    return .result(value: answer, dialog: "\(answer)")
  }
}

struct LogDiaper: AppIntent {
  static let title: LocalizedStringResource = "Log a diaper"
  static let openAppWhenRun = true
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresAuthentication
  @Parameter(title: "Diaper type") var type: DiaperType
  func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
    let answer = await Journal.run("diaper", type.rawValue)
    return .result(value: answer, dialog: "\(answer)")
  }
}

struct LogBottle: AppIntent {
  static let title: LocalizedStringResource = "Log a bottle"
  static let openAppWhenRun = true
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresAuthentication
  @Parameter(title: "Milliliters") var amount: Int
  func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
    let answer = await Journal.run("bottle", String(amount))
    return .result(value: answer, dialog: "\(answer)")
  }
}

struct StartFeed: AppIntent {
  static let title: LocalizedStringResource = "Start breastfeeding"
  static let openAppWhenRun = true
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresAuthentication
  @Parameter(title: "Side") var side: BreastSide
  func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
    let answer = await Journal.run("breast", side.rawValue)
    return .result(value: answer, dialog: "\(answer)")
  }
}

struct SwitchSide: AppIntent {
  static let title: LocalizedStringResource = "Switch sides"
  static let openAppWhenRun = true
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresAuthentication

  func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
    let answer = await Journal.run("switch")
    return .result(value: answer, dialog: "\(answer)")
  }
}

struct StartPump: AppIntent {
  static let title: LocalizedStringResource = "Start pumping"
  static let openAppWhenRun = true
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresAuthentication

  func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
    let answer = await Journal.run("pump")
    return .result(value: answer, dialog: "\(answer)")
  }
}

struct LogPump: AppIntent {
  static let title: LocalizedStringResource = "Log pumped milk"
  static let openAppWhenRun = true
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresAuthentication
  @Parameter(title: "Milliliters") var amount: Int
  func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
    let answer = await Journal.run("milk", String(amount))
    return .result(value: answer, dialog: "\(answer)")
  }
}

struct AskCare: AppIntent {
  static let title: LocalizedStringResource = "Ask about care"
  static let openAppWhenRun = true
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresAuthentication
  @Parameter(title: "Question") var question: Question
  func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
    let answer = await Journal.run(question.rawValue, TimeZone.current.identifier)
    return .result(value: answer, dialog: "\(answer)")
  }
}
struct Shortcuts: AppShortcutsProvider {
  static var appShortcuts: [AppShortcut] {
    AppShortcut(
      intent: StartSleep(), phrases: ["Start sleep in \(.applicationName)"],
      shortTitle: "Start sleep", systemImageName: "moon.fill")
    AppShortcut(
      intent: FinishSleep(), phrases: ["Finish sleep in \(.applicationName)"],
      shortTitle: "Finish sleep", systemImageName: "sunrise.fill")
    AppShortcut(
      intent: LogDiaper(), phrases: ["Log a diaper in \(.applicationName)"],
      shortTitle: "Log a diaper", systemImageName: "drop.fill")
    AppShortcut(
      intent: LogBottle(), phrases: ["Log a bottle in \(.applicationName)"],
      shortTitle: "Log a bottle", systemImageName: "waterbottle.fill")
    AppShortcut(
      intent: StartFeed(), phrases: ["Start breastfeeding in \(.applicationName)"],
      shortTitle: "Start breastfeeding", systemImageName: "heart.fill")
    AppShortcut(
      intent: SwitchSide(), phrases: ["Switch sides in \(.applicationName)"],
      shortTitle: "Switch sides", systemImageName: "arrow.left.arrow.right")
    AppShortcut(
      intent: StartPump(), phrases: ["Start pumping in \(.applicationName)"],
      shortTitle: "Start pumping", systemImageName: "timer")
    AppShortcut(
      intent: LogPump(), phrases: ["Log pumped milk in \(.applicationName)"],
      shortTitle: "Log pumped milk", systemImageName: "drop.fill")
    AppShortcut(
      intent: AskCare(), phrases: ["\(\.$question) in \(.applicationName)"],
      shortTitle: "Ask about care", systemImageName: "questionmark.circle")
  }
}
