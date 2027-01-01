import ActivityKit
import UIKit
import os

@available(iOS 17, *)
@MainActor final class Activities {
  static let shared = Activities()
  private struct Snapshot: Decodable {
    let timers: [CareTimer.Details]
    let preserve: Set<String>
    let edited: Set<String>
    let kinds: Set<String>
    var pushScope: String?
    var pendingDelivery: Bool?
    var pushRevision: UInt32?
    var reading: Bool?
  }
  private var latest = Snapshot(timers: [], preserve: [], edited: [], kinds: [])
  private var received = false
  private var syncing = false
  private var revision = 0
  private var identity: TimerIdentity?
  private var startToken: Data?
  private var starts: Task<Void, Never>?
  private var observers: [String: Task<Void, Never>] = [:]
  private var lastRegistration: Data?
  private var canStart: Bool {
    if #available(iOS 17.2, *) { return true }
    return false
  }
  private init() {
    NotificationCenter.default.addObserver(
      self, selector: #selector(sync), name: UIApplication.didBecomeActiveNotification, object: nil)
    Task {
      for await allowed in ActivityAuthorizationInfo().activityEnablementUpdates {
        bubsie_timers_allowed(allowed, canStart)
      }
    }
  }

  @available(iOS 17.2, *)
  func listen() {
    Task {
      for await activity in Activity<CareTimer>.activityUpdates {
        guard activity.content.state.sealed != nil, activity.content.state.details != nil else {
          continue
        }
        // A push-to-start can launch us before the app has a window.
        observe(activity)
        if UIApplication.shared.isProtectedDataAvailable {
          bubsie_action(0, "replay", "")
          Journal.pollBackground()
        }
      }
    }
  }

  func receive(_ json: String, api: URL?) {
    guard let snapshot = try? JSONDecoder().decode(Snapshot.self, from: Data(json.utf8)) else {
      return
    }
    if !UIApplication.shared.isProtectedDataAvailable && snapshot.pushRevision == nil { return }
    received = true
    if snapshot.pushRevision != latest.pushRevision || snapshot.kinds != latest.kinds {
      lastRegistration = nil
    }
    latest = snapshot
    if #available(iOS 17.2, *), snapshot.pendingDelivery != true {
      configure(snapshot.pushScope, api: api)
    }
    sync()
  }

  private func send(_ value: String) {
    bubsie_action(0, "timer-push", value)
    Task { @MainActor in Journal.pollBackground() }
  }

  @available(iOS 17.2, *)
  private func configure(_ scope: String?, api: URL?) {
    guard let scope, let api else {
      let revoke = identity != nil || TimerIdentity.saved != nil
      starts?.cancel()
      starts = nil
      startToken = nil
      identity = nil
      lastRegistration = nil
      for task in observers.values { task.cancel() }
      observers.removeAll()
      TimerIdentity.forget()
      if revoke { send("off") }
      return
    }
    do {
      let current = try TimerIdentity.load(scope, api: api)
      if identity?.topic != current.topic {
        starts?.cancel()
        identity = current
        startToken = Activity<CareTimer>.pushToStartToken
        starts = Task {
          for await token in Activity<CareTimer>.pushToStartTokenUpdates {
            guard !Task.isCancelled, identity?.topic == current.topic else { break }
            startToken = token
            register()
          }
        }
      }
      register()
    } catch { send("failed") }
  }

  private func observe(_ activity: Activity<CareTimer>) {
    guard observers[activity.id] == nil, TimerIdentity.saved != nil else { return }
    observers[activity.id] = Task {
      if let token = activity.pushToken { await receivedToken(token, for: activity) }
      for await token in activity.pushTokenUpdates {
        guard !Task.isCancelled else { return }
        await receivedToken(token, for: activity)
      }
      observers[activity.id] = nil
    }
  }

  private func receivedToken(_ token: Data, for activity: Activity<CareTimer>) async {
    if UIApplication.shared.isProtectedDataAvailable, latest.pushScope != nil {
      register()
      return
    }
    guard let recipient = TimerIdentity.saved, recipient.api.scheme == "https",
      let sealed = activity.content.state.sealed,
      let timer = TimerEnvelope.open(sealed, key: recipient.key),
      let proof = timer.proof, let until = timer.until, let installation = timer.installation
    else { return }
    let variables: [String: Any] = [
      "id": timer.id, "installation": installation, "proof": proof, "until": until,
      "token": token.hex,
    ]
    let query = """
      mutation($installation:String!,$id:String!,$token:String!,$proof:String!,$until:Int!) {
        returnTimerActivityToken(installation:$installation,id:$id,token:$token,proof:$proof,until:$until)
      }
      """
    var request = URLRequest(url: recipient.api, timeoutInterval: 8)
    request.httpMethod = "POST"
    request.setValue("application/json", forHTTPHeaderField: "Content-Type")
    request.httpBody = try? JSONSerialization.data(withJSONObject: [
      "query": query, "variables": variables,
    ])
    let session = URLSession(configuration: .ephemeral, delegate: NoRedirect(), delegateQueue: nil)
    defer { session.finishTasksAndInvalidate() }
    _ = try? await session.data(for: request)
  }

  private func register() {
    guard let scope = latest.pushScope, let identity, identity.scope == scope,
      latest.pendingDelivery != true, let startToken else { return }
    let activities = Activity<CareTimer>.activities.sorted { $0.id < $1.id }
    let tokens = activities.compactMap { activity -> [String: String]? in
      guard let token = activity.pushToken, let timer = activity.content.state.details else {
        return nil
      }
      return ["id": timer.id, "token": token.hex]
    }
    let body: [String: Any] = [
      "scope": scope, "topic": identity.topic,
      "apple": [
        "startToken": startToken.hex, "key": identity.key.base64EncodedString(), "tokens": tokens,
      ] as [String: Any],
    ]
    guard let data = try? JSONSerialization.data(withJSONObject: body, options: .sortedKeys),
      data != lastRegistration
    else { return }
    lastRegistration = data
    send(String(decoding: data, as: UTF8.self))
  }

  @objc private func sync() {
    bubsie_timers_allowed(ActivityAuthorizationInfo().areActivitiesEnabled, canStart)
    guard received else { return }
    revision += 1
    guard !syncing else { return }
    syncing = true
    Task {
      defer { syncing = false }
      while true {
        let current = revision
        let existing = Activity<CareTimer>.activities
        var showing: [String: Activity<CareTimer>] = [:]
        for activity in existing {
          guard current == revision else { break }
          guard let timer = activity.content.state.details else {
            await activity.end(nil, dismissalPolicy: .immediate)
            continue
          }
          if showing[timer.id] != nil {
            await activity.end(nil, dismissalPolicy: .immediate)
            continue
          }
          showing[timer.id] = activity
          observe(activity)
          if latest.timers.contains(where: { $0.id == timer.id }) { continue }
          if !latest.edited.contains(timer.id), latest.kinds.contains(timer.kind) {
            if let scope = timer.scope, latest.preserve.contains(scope) { continue }
            if activity.content.state.sealed != nil
              && (latest.reading == true || latest.pendingDelivery == true)
            {
              continue
            }
          }
          await activity.end(nil, dismissalPolicy: .immediate)
        }
        for timer in latest.timers {
          guard current == revision else { break }
          let content = ActivityContent(state: CareTimer.ContentState(local: timer), staleDate: nil)
          if let activity = showing[timer.id] {
            if activity.content.state.local != timer { await activity.update(content) }
          } else if UIApplication.shared.applicationState == .active
            && ActivityAuthorizationInfo().areActivitiesEnabled
          {
            do {
              let activity = try Activity.request(
                attributes: CareTimer(event: timer.id), content: content,
                pushType: latest.pushScope == nil ? nil : .token)
              observe(activity)
            } catch {
              Logger().error("Unable to show care timer: \(error.localizedDescription)")
            }
          }
        }
        register()
        if current == revision { break }
      }
    }
  }
}

extension Data {
  fileprivate var hex: String { map { String(format: "%02x", $0) }.joined() }
}

// Never forward an activity token to a second origin.
private final class NoRedirect: NSObject, URLSessionTaskDelegate {
  func urlSession(
    _ session: URLSession, task: URLSessionTask,
    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
    completionHandler: @escaping (URLRequest?) -> Void
  ) {
    completionHandler(nil)
  }
}
