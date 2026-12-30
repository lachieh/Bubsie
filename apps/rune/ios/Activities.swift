import ActivityKit
import UIKit
import os

@available(iOS 17, *)
@MainActor final class Activities {
  static let shared = Activities()
  private struct Snapshot: Decodable {
    let timers: [CareTimer.ContentState]
    let preserve: Set<String>
    let edited: Set<String>
    let kinds: Set<String>
  }
  private var latest = Snapshot(timers: [], preserve: [], edited: [], kinds: [])
  private var syncing = false
  private var revision = 0
  private init() {
    NotificationCenter.default.addObserver(
      self, selector: #selector(sync), name: UIApplication.didBecomeActiveNotification, object: nil)
    Task {
      for await allowed in ActivityAuthorizationInfo().activityEnablementUpdates {
        bubsie_timers_allowed(allowed)
      }
    }
  }
  func receive(_ json: String) {
    guard let snapshot = try? JSONDecoder().decode(Snapshot.self, from: Data(json.utf8)) else {
      return
    }
    latest = snapshot
    sync()
  }
  @objc private func sync() {
    bubsie_timers_allowed(ActivityAuthorizationInfo().areActivitiesEnabled)
    revision += 1
    guard !syncing else { return }
    syncing = true
    Task {
      defer { syncing = false }
      while true {
        let current = revision
        let existing = Activity<CareTimer>.activities
        for activity in existing
        where !latest.timers.contains(where: { $0.id == activity.attributes.event }) {
          guard current == revision else { break }
          if let scope = activity.content.state.scope, latest.preserve.contains(scope),
            latest.kinds.contains(activity.content.state.kind),
            !latest.edited.contains(activity.attributes.event)
          {
            continue
          }
          await activity.end(nil, dismissalPolicy: .immediate)
        }
        for timer in latest.timers {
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
              Logger().error("Unable to show care timer: \(error.localizedDescription)")
            }
          }
        }
        if current == revision { break }
      }
    }
  }
}
