import AppIntents
import BackgroundTasks
import WidgetKit
import Foundation
import UIKit

@_cdecl("install_shortcuts")
func installShortcuts() {
  Replay.register()
  #if !targetEnvironment(macCatalyst)
    if #available(iOS 17.2, *) { Task { @MainActor in Activities.shared.listen() } }
  #endif
  registerPicker()
  bubsie_register_settings {
    Task { @MainActor in
      guard let url = URL(string: UIApplication.openSettingsURLString) else { return }
      await UIApplication.shared.open(url)
    }
  }
  bubsie_register { id, pointer, endpoint in
    guard let pointer else { return }
    let text = String(cString: pointer)
    let api = endpoint.flatMap { URL(string: String(cString: $0)) }
    Task { @MainActor in
      if id == 0 {
        Replay.receive(text)
        Reminders.shared.receive(text)
        if #available(iOS 17, *) { Activities.shared.receive(text, api: api) }
      } else {
        Journal.finish(id, text)
      }
    }
  }
}

private struct VoiceError: LocalizedError, CustomLocalizedStringResourceConvertible {
  let message: String
  var errorDescription: String? { message }
  var localizedStringResource: LocalizedStringResource { "\(message)" }
}

@MainActor enum Journal {
  private struct Pending {
    let reply: CheckedContinuation<String, Never>
    let deadline: ContinuousClock.Instant
    let voiceScope: String?
  }

  private struct Answer: Decodable {
    let spoken: String
  }

  private static var pending: [UInt64: Pending] = [:]
  private static var sequence: UInt64 = 0
  private static let interrupted =
    "Check Bubsie on your iPhone before retrying. The action was interrupted."

  static func finish(_ id: UInt64, _ text: String) {
    guard let request = pending.removeValue(forKey: id) else { return }
    request.reply.resume(returning: .now < request.deadline ? text : interrupted)
  }

  private static func cancel(_ id: UInt64) {
    guard pending[id] != nil else { return }
    bubsie_cancel(id)
    finish(id, interrupted)
  }

  // Rune's engine can wake us from its API worker. Only the main actor may
  // poll or transfer the journal to a connecting window.
  static func pollBackground() {
    bubsie_poll_background {
      Task { @MainActor in Journal.pollBackground() }
    }
  }

  private static var unlockedScope: String? {
    guard UIApplication.shared.isProtectedDataAvailable,
      let scope = SharedControls.commands["scope"], !scope.isEmpty
    else { return nil }
    return scope
  }

  static func voice(_ action: String, _ value: String = "") async throws -> String {
    guard let scope = unlockedScope else {
      throw VoiceError(message: "Unlock your iPhone, open Bubsie and select a baby first.")
    }
    let text = await request("\(scope)/\(action)", value, inBackground: true, voiceScope: scope)
    try Task.checkCancellation()
    guard unlockedScope == scope else {
      throw VoiceError(message: "Check Bubsie on your iPhone before trying again.")
    }
    guard let answer = try? JSONDecoder().decode(Answer.self, from: Data(text.utf8)) else {
      throw VoiceError(message: text)
    }
    return answer.spoken
  }

  static func run(
    _ action: String, _ value: String = "", inBackground: Bool = false
  ) async -> String {
    if inBackground && !UIApplication.shared.isProtectedDataAvailable {
      return "Unlock your iPhone to use Bubsie."
    }
    let command: String
    if ["widget", "liveSwitch", "liveStop"].contains(action) {
      command = action
    } else {
      command = "\(SharedControls.commands["scope"] ?? "")/\(action)"
    }
    return await request(command, value, inBackground: inBackground, voiceScope: nil)
  }

  private static func request(
    _ command: String, _ value: String, inBackground: Bool, voiceScope: String?
  ) async -> String {
    sequence += 1
    let id = sequence
    let deadline = ContinuousClock.now + .seconds(10)
    return await withTaskCancellationHandler {
      await withCheckedContinuation { reply in
        pending[id] = Pending(reply: reply, deadline: deadline, voiceScope: voiceScope)
        guard !Task.isCancelled else { return cancel(id) }
        if voiceScope != nil {
          bubsie_voice(id, command, value) { id in
            MainActor.assumeIsolated {
              guard let request = Journal.pending[id], let scope = request.voiceScope else {
                return false
              }
              return .now < request.deadline && Journal.unlockedScope == scope
            }
          }
        } else {
          bubsie_action(id, command, value)
        }
        if inBackground { pollBackground() }
        Task { @MainActor in
          try? await Task.sleep(until: deadline, clock: .continuous)
          cancel(id)
        }
      }
    } onCancel: {
      Task { @MainActor in cancel(id) }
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
  case lastFeed, lastSide, elapsed, diapers, missed, overnight
  static let typeDisplayRepresentation: TypeDisplayRepresentation = "Care question"
  static let caseDisplayRepresentations: [Self: DisplayRepresentation] = [
    .lastFeed: "When was the last feed", .lastSide: "Which side was last",
    .elapsed: "How long have the timers been running", .diapers: "How many diapers today",
    .missed: "What did I miss", .overnight: "What happened overnight",
  ]
}

struct StartSleep: AppIntent {
  static let title: LocalizedStringResource = "Start sleep"
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresLocalDeviceAuthentication

  func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
    let answer = try await Journal.voice("sleep")
    return .result(value: answer, dialog: "\(answer)")
  }
}

struct FinishSleep: AppIntent {
  static let title: LocalizedStringResource = "Finish sleep"
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresLocalDeviceAuthentication

  func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
    let answer = try await Journal.voice("finishSleep")
    return .result(value: answer, dialog: "\(answer)")
  }
}

struct LogDiaper: AppIntent {
  static let title: LocalizedStringResource = "Log a diaper"
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresLocalDeviceAuthentication
  @Parameter(title: "Diaper type", requestValueDialog: "Wet, soiled, or both?") var type: DiaperType
  func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
    let answer = try await Journal.voice("diaper", type.rawValue)
    return .result(value: answer, dialog: "\(answer)")
  }
}

struct LogBottle: AppIntent {
  static let title: LocalizedStringResource = "Log a bottle"
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresLocalDeviceAuthentication
  @Parameter(title: "Milliliters", requestValueDialog: "How many milliliters?") var amount: Int
  func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
    let answer = try await Journal.voice("bottle", String(amount))
    return .result(value: answer, dialog: "\(answer)")
  }
}

struct StartFeed: AppIntent {
  static let title: LocalizedStringResource = "Start breastfeeding"
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresLocalDeviceAuthentication
  @Parameter(title: "Side", requestValueDialog: "Left or right?") var side: BreastSide
  func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
    let answer = try await Journal.voice("breast", side.rawValue)
    return .result(value: answer, dialog: "\(answer)")
  }
}

struct SwitchSide: AppIntent {
  static let title: LocalizedStringResource = "Switch sides"
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresLocalDeviceAuthentication

  func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
    let answer = try await Journal.voice("switch")
    return .result(value: answer, dialog: "\(answer)")
  }
}

struct StartPump: AppIntent {
  static let title: LocalizedStringResource = "Start pumping"
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresLocalDeviceAuthentication

  func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
    let answer = try await Journal.voice("pump")
    return .result(value: answer, dialog: "\(answer)")
  }
}

struct LogPump: AppIntent {
  static let title: LocalizedStringResource = "Log pumped milk"
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresLocalDeviceAuthentication
  @Parameter(title: "Milliliters", requestValueDialog: "How many milliliters?") var amount: Int
  func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
    let answer = try await Journal.voice("milk", String(amount))
    return .result(value: answer, dialog: "\(answer)")
  }
}

struct AskCare: AppIntent {
  static let title: LocalizedStringResource = "Ask about care"
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresLocalDeviceAuthentication
  @Parameter(title: "Question", requestValueDialog: "What would you like to know about care?")
  var question: Question
  func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
    let answer = try await Journal.voice(question.rawValue, TimeZone.current.identifier)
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
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresLocalDeviceAuthentication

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

    guard let scope = SharedControls.commands["scope"], !scope.isEmpty else {
      return "Open Bubsie and select a baby first."
    }
    let choice = if let action { action } else { try await choose() }
    try Task.checkCancellation()
    guard scope == SharedControls.commands["scope"] else {
      return "Check the selected child in Bubsie and try again."
    }
    switch choice {
    case .startSleep: return try await Journal.voice("sleep")
    case .finishSleep: return try await Journal.voice("finishSleep")
    case .feedLeft: return try await Journal.voice("breast", "left")
    case .feedRight: return try await Journal.voice("breast", "right")
    case .startPump: return try await Journal.voice("pump")
    case .wetDiaper:
      if let last = Self.lastDiaper, last.scope == scope, .now - last.time < .seconds(3) {
        return "Check Bubsie before logging another wet diaper."
      }
      let answer = try await Journal.voice("diaper", "wet")
      Self.lastDiaper = (scope, .now)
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
      intent: LogDiaper(),
      phrases: [
        "Log a diaper in \(.applicationName)", "Log a \(\.$type) diaper in \(.applicationName)",
      ],
      shortTitle: "Log a diaper", systemImageName: "drop.fill")
    AppShortcut(
      intent: LogBottle(), phrases: ["Log a bottle in \(.applicationName)"],
      shortTitle: "Log a bottle", systemImageName: "waterbottle.fill")
    AppShortcut(
      intent: StartFeed(),
      phrases: [
        "Start breastfeeding in \(.applicationName)",
        "Start breastfeeding on the \(\.$side) in \(.applicationName)",
      ],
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
      intent: AskCare(),
      phrases: [
        "\(\.$question) in \(.applicationName)", "Ask \(.applicationName) \(\.$question)",
      ],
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
        guard UIApplication.shared.isProtectedDataAvailable else {
          finish(false)
          return
        }
        bubsie_action(0, "replay", "")
        Journal.pollBackground()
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
    if #available(iOS 17, *) {
      HomeStore.publish(snapshot["home"], scope: commands["scope"])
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
