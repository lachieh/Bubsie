import AppIntents
import Foundation
import WidgetKit

enum HomeStore {
  static let stats = "app.bubsie.mobile.day-stats"
  static let starter = "app.bubsie.mobile.timer-starter"

  private static var file: URL? {
    FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: SharedControls.group)?
      .appendingPathComponent("home-v1.json")
  }

  static func current(at now: Date) -> HomeRecord? {
    guard let file, let data = try? Data(contentsOf: file),
      let record = try? JSONDecoder().decode(HomeRecord.self, from: data),
      record.zone == TimeZone.current.identifier,
      record.home.valid(at: now, scope: SharedControls.commands["scope"])
    else { return nil }
    return record
  }

  static func retryPolicy(at now: Date) -> TimelineReloadPolicy {
    guard let file, FileManager.default.fileExists(atPath: file.path),
      !FileManager.default.isReadableFile(atPath: file.path)
    else { return .never }
    return .after(now.addingTimeInterval(15 * 60))
  }

  #if !WIDGET
    @MainActor static func publish(_ object: Any?, scope: String?) {
      guard let file else { return }
      let now = Date()
      if let home = HomeSnapshot.decode(object), home.valid(at: now, scope: scope) {
        guard current(at: now)?.home != home else { return }
        do {
          try JSONEncoder().encode(HomeRecord(home: home)).write(
            to: file, options: [.atomic, .completeFileProtection])
        } catch {
          try? FileManager.default.removeItem(at: file)
        }
      } else {
        try? FileManager.default.removeItem(at: file)
      }
      reload()
    }

    static func reload() {
      WidgetCenter.shared.reloadTimelines(ofKind: stats)
      WidgetCenter.shared.reloadTimelines(ofKind: starter)
    }
  #endif
}

@available(iOS 17, *)
struct HomeCareIntent: LiveActivityIntent {
  static let title: LocalizedStringResource = "Log care from the Home Screen"
  static let isDiscoverable = false
  static let authenticationPolicy: IntentAuthenticationPolicy = .requiresLocalDeviceAuthentication
  // Rune currently attaches the host journal when the application scene connects.
  static let openAppWhenRun = true

  @Parameter(title: "Widget revision") var revision: String
  @Parameter(title: "Care action") var command: String

  init() {}
  init(_ command: String, revision: String) {
    self.command = command
    self.revision = revision
  }

  @MainActor func perform() async throws -> some IntentResult {
    #if !WIDGET
      guard let command = HomeStore.current(at: Date())?.request(command, from: revision) else {
        HomeStore.reload()
        throw HomeCareError()
      }
      guard await Journal.run("widget", command) == "Accepted" else {
        HomeStore.reload()
        throw HomeCareError()
      }
    #endif
    return .result()
  }
}

private struct HomeCareError: LocalizedError {
  var errorDescription: String? { "Check the latest log in Bubsie before trying again." }
}
