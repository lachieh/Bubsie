import Foundation
import UserNotifications

func checkReminders() throws {
  let now = Date(timeIntervalSince1970: 1000)
  let json = #"{"reminders":{"enabled":true,"silent":false,"items":{"aa/feed":1060000,"bb/sleep":1120000,"cc/pump":900000}}}"#
  let schedule = try JSONDecoder().decode(ReminderSchedule.Snapshot.self, from: Data(json.utf8)).reminders
  let first = schedule.requests(pending: [], now: now)
  precondition(first.count == 2)
  precondition(first[0].content.title == "Feeding reminder")
  precondition(first[0].content.sound != nil)
  precondition(first[1].content.title == "Sleep reminder")
  let trigger = first[0].trigger as! UNTimeIntervalNotificationTrigger
  precondition(trigger.timeInterval == 60 && !trigger.repeats)
  precondition(schedule.requests(pending: first, now: now).isEmpty)
  precondition(schedule.requests(pending: [], now: now.addingTimeInterval(120)).isEmpty)
  let ids = first.map(\.identifier) + ["unrelated"]
  precondition(schedule.obsolete(ids).isEmpty)
  let night = ReminderSchedule(enabled: true, silent: true, items: schedule.items)
  let quiet = night.requests(pending: first, now: now)
  precondition(quiet.map(\.identifier) == first.map(\.identifier))
  precondition(quiet.allSatisfy { $0.content.sound == nil && $0.content.interruptionLevel == .passive })
  precondition(schedule.requests(pending: quiet, now: now).count == 2)
  let edit = ReminderSchedule(enabled: true, silent: false, items: ["aa/feed": 1150000, "bb/sleep": 1120000])
  precondition(edit.obsolete(ids) == [first[0].identifier])
  precondition(edit.requests(pending: first, now: now).count == 1)
  let cleared = ReminderSchedule(enabled: false, silent: false, items: [:])
  precondition(cleared.obsolete(ids) == first.map(\.identifier))
}
