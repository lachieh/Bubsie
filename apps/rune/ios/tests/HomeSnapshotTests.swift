import Foundation

// Read an actual scoped snapshot emitted by Rune's synthetic family test.
@main
enum HomeSnapshotTests {
  static func main() throws {
    let data = try Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1]))
    let object = try JSONSerialization.jsonObject(with: data)
    guard let snapshot = HomeSnapshot.decode(object), let first = snapshot.frames.first?.at,
      let diaper = snapshot.actions.last?.command
    else { fatalError("The Swift widget can’t read Rune’s day") }
    let record = HomeRecord(home: snapshot)
    let saved = try JSONEncoder().encode(record)
    let copy = try JSONDecoder().decode(HomeRecord.self, from: saved)
    precondition(copy.home == snapshot && copy.revision == record.revision)
    precondition(snapshot.valid(at: first, scope: snapshot.scope))
    precondition(!snapshot.valid(at: first, scope: nil))
    precondition(!snapshot.valid(at: first, scope: "another-child"))
    precondition(!snapshot.valid(at: first.addingTimeInterval(-1), scope: snapshot.scope))
    precondition(!snapshot.valid(at: snapshot.expires, scope: snapshot.scope))
    precondition(HomeSnapshot.decode(["baby": "Incomplete"]) == nil)
    precondition(copy.request(diaper, from: record.revision) == "\(diaper)/\(record.revision)")
    precondition(copy.request(diaper + "/finish", from: record.revision) == nil)
    precondition(HomeRecord(home: snapshot).request(diaper, from: record.revision) == nil)

    let now = first.addingTimeInterval(361)
    let entries = copy.entries(at: now)
    precondition(entries.count == 6 && entries.first?.date == now)
    precondition(entries[0].content?.stats.first?.since == "23m ago")
    precondition(entries[0].content?.actions[1].start == first)
    precondition(entries[1].content?.stats[1].value == "3h 33m")
    precondition(entries.last?.date == snapshot.expires && entries.last?.content == nil)
    precondition(copy.entries(at: snapshot.expires).allSatisfy { $0.content == nil })
    print("Home Screen snapshot, timeline, expiry and button checks passed")
  }
}
