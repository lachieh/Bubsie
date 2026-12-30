import AppIntents
import BackgroundTasks
import WidgetKit
import Foundation
import UIKit

@_cdecl("install_shortcuts")
func installShortcuts() {
  Replay.register()
  registerPicker()
  bubsie_register_settings {
    Task { @MainActor in
      guard let url = URL(string: UIApplication.openSettingsURLString) else { return }
      await UIApplication.shared.open(url)
    }
  }
  bubsie_register { id, pointer in
    guard let pointer else { return }
    let text = String(cString: pointer)
    Task { @MainActor in
      if id == 0 {
        Replay.receive(text)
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
      let command: String
      if ["widget", "liveSwitch", "liveStop"].contains(action) {
        command = action
      } else {
        command = "\(SharedControls.commands["scope"] ?? "")/\(action)"
      }
      bubsie_action(id, command, value)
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

enum QuickLogAction: String, AppEnum {
  case startSleep, finishSleep, wetDiaper, feedLeft, feedRight, startPump
  static let typeDisplayRepresentation: TypeDisplayRepresentation = "Care action"
  static let caseDisplayRepresentations: [Self: DisplayRepresentation] = [
    .startSleep: .init(title: "Start Sleep", image: .init(systemName: "moon.fill")),
    .finishSleep: .init(title: "Finish Sleep", image: .init(systemName: "sunrise.fill")),
    .wetDiaper: .init(title: "Log Wet Diaper", image: .init(systemName: "drop.fill")),
    .feedLeft: .init(title: "Breastfeed Left", image: .init(systemName: "arrow.left.circle.fill")),
    .feedRight: .init(title: "Breastfeed Right", image: .init(systemName: "arrow.right.circle.fill")),
    .startPump: .init(title: "Start Pumping", image: .init(systemName: "timer")),
  ]
}

struct QuickLog: AppIntent {
  static let title: LocalizedStringResource = "Log Baby Care"
  static let description = IntentDescription(
    "Log care for the selected baby. Save a favorite or choose each time you press the Action button.",
    searchKeywords: ["Action button", "quick log", "sleep", "diaper", "feeding", "pumping"])
  static let openAppWhenRun = true
  @available(iOS 26, *)
  static var supportedModes: IntentModes { .foreground }
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresAuthentication

  @Parameter(
    title: "Care action", description: "Leave empty to show the menu each time.",
    inputConnectionBehavior: .never)
  var action: QuickLogAction?
  static var parameterSummary: some ParameterSummary { Summary("\(\.$action) in Bubsie") }

  @MainActor private static var inProgress = false
  @MainActor private static var lastDiaper: (scope: String, time: ContinuousClock.Instant)?

  @MainActor
  func run(choose: @MainActor () async throws -> QuickLogAction) async throws -> String {
    guard !Self.inProgress else { return "A quick log is already in progress." }
    Self.inProgress = true
    defer { Self.inProgress = false }

    let scope = SharedControls.commands["scope"]
    let choice = if let action { action } else { try await choose() }
    try Task.checkCancellation()
    guard scope == SharedControls.commands["scope"] else {
      return "Check the selected child in Bubsie and try again."
    }
    switch choice {
    case .startSleep: return await Journal.run("sleep")
    case .finishSleep: return await Journal.run("finishSleep")
    case .feedLeft: return await Journal.run("breast", "left")
    case .feedRight: return await Journal.run("breast", "right")
    case .startPump: return await Journal.run("pump")
    case .wetDiaper:
      // Match the three-second repeat guard on Rune's care controls for instant logs.
      if let last = Self.lastDiaper, last.scope == scope, .now - last.time < .seconds(3) {
        return "Check Bubsie before logging another wet diaper."
      }
      let answer = await Journal.run("diaper", "wet")
      if let scope { Self.lastDiaper = (scope, .now) }
      return answer
    }
  }

  @MainActor
  func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
    let answer = try await run {
      try await $action.requestDisambiguation(
        among: QuickLogAction.allCases, dialog: "What would you like to log?")
    }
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
    AppShortcut(
      intent: QuickLog(),
      phrases: ["Log baby care in \(.applicationName)", "Quick log in \(.applicationName)"],
      shortTitle: "Log Baby Care", systemImageName: "plus.circle.fill")
  }
}

@MainActor private enum Replay {
  nonisolated private static let identifier = "app.bubsie.mobile.replay"
  private static var active: BGTask?
  private static var scheduled: Bool?

  nonisolated static func register() {
    BGTaskScheduler.shared.register(forTaskWithIdentifier: identifier, using: .main) { task in
      MainActor.assumeIsolated {
        active = task
        task.expirationHandler = {
          Task { @MainActor in
            guard active === task else { return }
            finish(false)
          }
        }
        scheduled = false
        schedule(true)
        bubsie_action(0, "replay", "")
      }
    }
  }

  static func receive(_ text: String) {
    guard let snapshot = try? JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: Any]
    else { return }
    let commands = (snapshot["commands"] as? [String: Any] ?? [:]).compactMapValues { $0 as? String }
    if commands != SharedControls.commands {
      SharedControls.commands = commands
      if #available(iOS 18, *) { ControlCenter.shared.reloadAllControls() }
    }
    // Storage can be unavailable before first unlock. Keep the retry in that case.
    guard let pending = snapshot["replayPending"] as? Bool else {
      finish(false)
      return
    }
    schedule(pending)
    if !pending { finish(true) }
  }

  private static func finish(_ success: Bool) {
    guard let task = active else { return }
    active = nil
    task.expirationHandler = nil
    task.setTaskCompleted(success: success)
  }

  private static func schedule(_ pending: Bool) {
    guard scheduled != pending else { return }
    if !pending {
      BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: identifier)
      scheduled = false
      return
    }
    let request = BGProcessingTaskRequest(identifier: identifier)
    request.requiresNetworkConnectivity = true
    do {
      try BGTaskScheduler.shared.submit(request)
      scheduled = true
    } catch {
      scheduled = nil
    }
  }
}
