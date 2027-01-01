import Foundation

@main
enum TimerEnvelopeTests {
  static func main() throws {
    let fixture = try Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1]))
    let values = try JSONDecoder().decode([String: String].self, from: fixture)
    let key = Data(base64Encoded: values["key"]!)!
    let envelope = values["sealed"]!
    let state = TimerEnvelope.open(envelope, key: key)
    precondition(state?.id == values["id"])
    precondition(state?.kind == "sleep" && state?.start == 1_800_000_000)
    precondition(TimerEnvelope.open(envelope, key: Data(repeating: 0, count: 32)) == nil)
    precondition(TimerEnvelope.open("", key: key) == nil)
    print("Swift decoded the server's timer and rejected a different registration.")
  }
}
