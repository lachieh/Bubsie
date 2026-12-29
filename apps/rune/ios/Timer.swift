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
      _ = await Journal.run(changeSide ? "switch" : "stop", event)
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
  @Parameter(title: "Start sleep") var sleep: Bool
  init() {}
  init(sleep: Bool) { self.sleep = sleep }
  func perform() async throws -> some IntentResult {
    #if !WIDGET
      if sleep {
        _ = await Journal.run("sleep")
      } else {
        _ = await Journal.run("diaper", "wet")
      }
    #endif
    return .result()
  }
}
