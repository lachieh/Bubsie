import CryptoKit
import Foundation

struct TimerEnvelope: Decodable {
  let id: String
  let kind: String
  let start: Double
  let proof: String?
  let until: Int?
  let installation: String?

  static func open(_ sealed: String, key: Data) -> TimerEnvelope? {
    guard key.count == 32, let data = Data(base64Encoded: sealed),
      let box = try? AES.GCM.SealedBox(combined: data),
      let plaintext = try? AES.GCM.open(box, using: SymmetricKey(data: key)),
      let timer = try? JSONDecoder().decode(Self.self, from: plaintext),
      UUID(uuidString: timer.id) != nil, ["sleep", "feed", "pump"].contains(timer.kind)
    else { return nil }
    return timer
  }
}

#if os(iOS)
  // The extension needs just the key to draw a timer after first unlock.
  enum TimerKey {
    static var file: URL? {
      FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: SharedControls.group)?
        .appendingPathComponent("activity-key")
    }
    static var shared: Data? {
      guard let file, let key = try? Data(contentsOf: file), key.count == 32 else { return nil }
      return key
    }
  }

  #if !WIDGET
    struct TimerIdentity: Codable {
      let scope: String
      let key: Data
      let topic: String
      let api: URL

      private static var file: URL? {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first?
          .appendingPathComponent("timer-delivery.json")
      }
      static var saved: Self? {
        guard let file, let data = try? Data(contentsOf: file) else { return nil }
        return try? JSONDecoder().decode(Self.self, from: data)
      }
      static func forget() {
        for url in [TimerKey.file, file].compactMap({ $0 }) {
          try? FileManager.default.removeItem(at: url)
        }
      }
      private static func save(_ data: Data, to url: URL) throws {
        var file = url
        try data.write(to: file, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try file.setResourceValues(values)
      }
      static func load(_ scope: String, api: URL) throws -> Self {
        guard let file, let shared = TimerKey.file else { throw CocoaError(.fileWriteUnknown) }
        if let saved, saved.scope == scope, saved.api == api {
          if TimerKey.shared != saved.key { try save(saved.key, to: shared) }
          return saved
        }
        forget()
        try FileManager.default.createDirectory(
          at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        let key = SymmetricKey(size: .bits256).withUnsafeBytes { Data($0) }
        let identity = Self(scope: scope, key: key, topic: UUID().uuidString.lowercased(), api: api)
        try save(JSONEncoder().encode(identity), to: file)
        try save(key, to: shared)
        return identity
      }
    }
  #endif
#endif
