import ActivityKit
import UIKit
import os

@available(iOS 16.2, *)
@MainActor final class Activities {
  static let shared = Activities()
  private var latest: [CareTimer.ContentState] = []
  private var syncing = false
  private var revision = 0
  private init() {
    NotificationCenter.default.addObserver(
      self, selector: #selector(sync), name: UIApplication.didBecomeActiveNotification, object: nil)
  }
  func receive(_ json: String) {
    guard
      let timers = try? JSONDecoder().decode([CareTimer.ContentState].self, from: Data(json.utf8))
    else { return }
    latest = timers
    sync()
  }
  @objc private func sync() {
    revision += 1
    guard !syncing else { return }
    syncing = true
    Task {
      defer { syncing = false }
      while true {
        let current = revision
        let existing = Activity<CareTimer>.activities
        for activity in existing
        where !latest.contains(where: { $0.id == activity.attributes.event }) {
          await activity.end(nil, dismissalPolicy: .immediate)
        }
        for timer in latest {
          guard current == revision else { break }
          let content = ActivityContent(state: timer, staleDate: nil)
          if let activity = existing.first(where: { $0.attributes.event == timer.id }) {
            if activity.content.state != timer { await activity.update(content) }
          } else if UIApplication.shared.applicationState == .active
            && ActivityAuthorizationInfo().areActivitiesEnabled
          {
            do {
              _ = try Activity.request(attributes: CareTimer(event: timer.id), content: content)
            } catch {
              Logger().error("Unable to show care timer: \\(error.localizedDescription)")
            }
          }
        }
        if current == revision { break }
      }
    }
  }
}
