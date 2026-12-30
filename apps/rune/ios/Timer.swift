import ActivityKit
import AppIntents
import Foundation

#if !WIDGET
  import UIKit
#endif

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
  enum Action: String { case sleep, diaper, feed }

  static let title: LocalizedStringResource = "Quick care"
  static let isDiscoverable = false
  static let openAppWhenRun = true
  #if compiler(>=6.2)
    @available(iOS 26, *)
    static var supportedModes: IntentModes { .foreground(.immediate) }
  #endif
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresLocalDeviceAuthentication

  // WidgetKit can archive a control while the App Group file is locked.
  // Only the action belongs in the control. Journal.run reads the scope after unlock.
  @Parameter(title: "Command", default: "") var command: String
  init() {}
  init(_ action: Action) {
    command = action.rawValue
  }
  @MainActor func perform() async throws -> some IntentResult & ProvidesDialog {
    #if WIDGET
      return .result(dialog: "Open Bubsie to use this control.")
    #else
      guard UIApplication.shared.isProtectedDataAvailable else {
        return .result(dialog: "Unlock your iPhone and try again.")
      }
      guard let action = Action(rawValue: command) else {
        return .result(dialog: "Open Bubsie to refresh this control.")
      }
      let answer = await Journal.run("quickCare", action.rawValue)
      return .result(dialog: "\(answer)")
    #endif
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
