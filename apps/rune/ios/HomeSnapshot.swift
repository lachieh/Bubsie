import Foundation

enum HomeKind: String, Codable, CaseIterable {
  case feed, sleep, diaper
}

struct HomeStat: Codable, Equatable {
  let kind: HomeKind
  let shape: Int
  let title: String
  let value: String
  let since: String?
  let detail: String?
  let running: Bool
  let spoken: String
}

struct HomeButton: Codable, Equatable {
  let kind: HomeKind
  let name: String
  let variant: String
  let instant: Bool
  let running: String
  let start: Date?
  let paused: Int?
  let command: String?
}

struct HomeFrame: Codable, Equatable {
  let at: Date
  let stats: [HomeStat]
}

struct HomeSnapshot: Codable, Equatable {
  let scope: String
  let baby: String
  let expires: Date
  let frames: [HomeFrame]
  let actions: [HomeButton]
  let shapes: [[Double]]

  static func decode(_ object: Any?) -> Self? {
    guard let object, JSONSerialization.isValidJSONObject(object),
      let data = try? JSONSerialization.data(withJSONObject: object)
    else { return nil }
    let decoder = JSONDecoder()
    decoder.dateDecodingStrategy = .millisecondsSince1970
    return try? decoder.decode(Self.self, from: data)
  }

  func valid(at now: Date, scope current: String?) -> Bool {
    guard let first = frames.first?.at, first <= now, now < expires,
      expires.timeIntervalSince(first) <= 30 * 60, scope == current, !scope.isEmpty,
      !baby.isEmpty, actions.map(\.kind) == HomeKind.allCases,
      actions.allSatisfy({ $0.command?.hasPrefix("\(scope)/home/\($0.kind.rawValue)/") ?? true })
    else { return false }
    return frames.allSatisfy {
      $0.at >= first && $0.at < expires && $0.stats.map(\.kind) == HomeKind.allCases
    }
  }
}

struct HomeEntry {
  let date: Date
  var content: Content?

  struct Content {
    let revision: String
    let baby: String
    let stats: [HomeStat]
    let actions: [HomeButton]
    let shapes: [[Double]]
  }
}

// A new revision also invalidates old archived buttons after a switch away
// and back to the very same account or child.
struct HomeRecord: Codable {
  var revision = UUID().uuidString
  var zone = TimeZone.current.identifier
  let home: HomeSnapshot

  func entries(at now: Date) -> [HomeEntry] {
    let frames = home.frames.drop(while: { $0.at <= now })
    guard let current = home.frames.last(where: { $0.at <= now }), now < home.expires
    else { return [HomeEntry(date: now)] }
    let entries = ([current] + frames).map { frame in
      HomeEntry(
        date: max(frame.at, now),
        content: .init(
          revision: revision, baby: home.baby, stats: frame.stats, actions: home.actions,
          shapes: home.shapes))
    }
    // WidgetKit may defer reloading. Already schedule removal of private data.
    return entries + [HomeEntry(date: home.expires)]
  }

  func request(_ command: String, from displayed: String) -> String? {
    guard revision == displayed, home.actions.contains(where: { $0.command == command })
    else { return nil }
    // A retry of an archived tap must refer to the same journal entry.
    return "\(command)/\(revision)"
  }
}
