import UIKit
import UserNotifications
import os

struct ReminderSchedule: Decodable, Equatable {
  struct Snapshot: Decodable {
    let reminders: ReminderSchedule
  }

  static let prefix = "bubsie.reminder."
  let enabled: Bool
  let silent: Bool
  let items: [String: Int64]

  // Include the deadline so a late delivery can never be mistaken for the next log.
  private func identifier(_ key: String, _ at: Int64) -> String {
    "\(Self.prefix)\(key).\(at)"
  }

  func obsolete(_ identifiers: [String]) -> [String] {
    let keep = Set(items.map { identifier($0.key, $0.value) })
    return identifiers.filter { $0.hasPrefix(Self.prefix) && !keep.contains($0) }
  }

  func requests(pending: [UNNotificationRequest], now: Date) -> [UNNotificationRequest] {
    let existing = Dictionary(uniqueKeysWithValues: pending.map { ($0.identifier, $0) })
    let titles = ["feed": "Feeding", "pump": "Pumping", "diaper": "Diaper", "sleep": "Sleep"]
    var requests: [UNNotificationRequest] = []
    for (key, at) in items.sorted(by: { $0.value < $1.value }) {
      let delay = Double(at) / 1000 - now.timeIntervalSince1970
      guard delay > 0, let kind = key.split(separator: "/").last,
        let title = titles[String(kind)] else { continue }
      let id = identifier(key, at)
      if let request = existing[id], (request.content.sound == nil) == silent { continue }
      let content = UNMutableNotificationContent()
      content.title = "\(title) reminder"
      content.body = "Open Bubsie to check your log."
      content.sound = silent ? nil : .default
      content.interruptionLevel = silent ? .passive : .active
      let trigger = UNTimeIntervalNotificationTrigger(timeInterval: max(delay, 1), repeats: false)
      requests.append(UNNotificationRequest(identifier: id, content: content, trigger: trigger))
    }
    return requests
  }
}

@MainActor final class Reminders: NSObject, UNUserNotificationCenterDelegate {
  static let shared = Reminders()
  private let center = UNUserNotificationCenter.current()
  private var latest: ReminderSchedule?
  private var syncing = false
  private var revision = 0

  private override init() {
    super.init()
    center.delegate = self
    NotificationCenter.default.addObserver(
      self, selector: #selector(sync), name: UIKit.UIApplication.didBecomeActiveNotification, object: nil)
  }

  func receive(_ json: String) {
    guard let schedule = try? JSONDecoder().decode(ReminderSchedule.Snapshot.self, from: Data(json.utf8)).reminders,
      schedule != latest else { return }
    latest = schedule
    sync()
  }

  @objc private func sync() {
    revision += 1
    guard !syncing else { return }
    syncing = true
    Task {
      defer { syncing = false }
      while let schedule = latest {
        let current = revision
        var status = await center.notificationSettings().authorizationStatus
        guard current == revision else { continue }
        if status == .notDetermined && schedule.enabled && UIKit.UIApplication.shared.applicationState == .active {
          _ = try? await center.requestAuthorization(options: [.alert, .sound])
          status = await center.notificationSettings().authorizationStatus
        }
        let allowed = status == .authorized || status == .provisional || status == .ephemeral
        if status != .notDetermined { bubsie_reminders_allowed(allowed) }
        let pending = await center.pendingNotificationRequests()
        let delivered = await center.deliveredNotifications()
        guard current == revision else { continue }
        center.removePendingNotificationRequests(withIdentifiers: schedule.obsolete(pending.map(\.identifier)))
        center.removeDeliveredNotifications(withIdentifiers: schedule.obsolete(delivered.map(\.request.identifier)))
        if allowed {
          for request in schedule.requests(pending: pending, now: Date()) {
            guard current == revision else { break }
            do {
              try await center.add(request)
            } catch {
              Logger().error("Unable to schedule care reminder: \(error.localizedDescription)")
            }
          }
        }
        if current == revision { break }
      }
    }
  }

  nonisolated func userNotificationCenter(
    _ center: UNUserNotificationCenter, willPresent notification: UNNotification
  ) async -> UNNotificationPresentationOptions {
    let id = notification.request.identifier
    guard let schedule = await latest, id.hasPrefix(ReminderSchedule.prefix),
      schedule.obsolete([id]).isEmpty else { return [] }
    return schedule.silent ? [.list] : [.banner, .list, .sound]
  }
}
