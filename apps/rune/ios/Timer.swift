import ActivityKit
import AppIntents
import Foundation

@available(iOS 17, *)
struct CareTimer: ActivityAttributes {
  struct ContentState: Codable, Hashable {
    let scope: String?
    let id: String
    let baby: String
    let kind: String
    let side: String?
    let start: Double
  }
  let event: String
}

@available(iOS 17, *)
struct TimerButton: LiveActivityIntent {
  static let title: LocalizedStringResource = "Control care timer"
  static let isDiscoverable = false
  static let openAppWhenRun = true
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresAuthentication
  @Parameter(title: "Event") var event: String
  @Parameter(title: "Switch sides") var changeSide: Bool
  init() {}
  init(_ id: String, switchSide: Bool = false) {
    event = id
    changeSide = switchSide
  }
  func perform() async throws -> some IntentResult {
    #if !WIDGET
      _ = await Journal.run(changeSide ? "liveSwitch" : "liveStop", event)
    #endif
    return .result()
  }
}

@available(iOS 18, *)
struct QuickCare: LiveActivityIntent {
  static let title: LocalizedStringResource = "Quick care"
  static let isDiscoverable = false
  static let openAppWhenRun = true
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresAuthentication
  @Parameter(title: "Command") var command: String
  init() {}
  init(sleep: Bool) {
    command = SharedControls.commands[sleep ? "sleep" : "diaper"] ?? ""
  }
  func perform() async throws -> some IntentResult {
    #if !WIDGET
      if !command.isEmpty { _ = await Journal.run("widget", command) }
    #endif
    return .result()
  }
}

// The extension gets only scoped commands. The app remains the sole journal writer.
enum SharedControls {
  static let group = "group.app.bubsie.mobile"
  private static var file: URL? {
    FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group)?
      .appendingPathComponent("controls.json")
  }
  static var commands: [String: String] {
    get {
      guard let file, let data = try? Data(contentsOf: file) else { return [:] }
      return (try? JSONDecoder().decode([String: String].self, from: data)) ?? [:]
    }
    set {
      guard let file else { return }
      try? JSONEncoder().encode(newValue).write(to: file, options: [.atomic, .completeFileProtection])
    }
  }
}
