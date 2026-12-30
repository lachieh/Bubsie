import ActivityKit
import SwiftUI
import WidgetKit

extension CareTimer.ContentState {
  var symbol: String {
    switch kind {
    case "Sleep": return "moon.fill"
    case "Pump": return "drop.fill"
    default: return "heart.fill"
    }
  }
  var title: String { [kind, side].compactMap { $0 }.joined(separator: " · ") }
  var elapsed: some View {
    Text(Date(timeIntervalSince1970: start), style: .timer)
      .monospacedDigit().lineLimit(1).minimumScaleFactor(0.65)
  }
  var buttons: some View {
    HStack {
      if kind == "Feed", side == "Left" || side == "Right" {
        Button(intent: TimerButton("\(scope ?? "")/\(id)", switchSide: true)) {
          Label("Switch", systemImage: "arrow.left.arrow.right")
        }
      }
      Button(intent: TimerButton("\(scope ?? "")/\(id)")) {
        Label("Stop", systemImage: "stop.fill")
      }.tint(.orange)
    }.buttonStyle(.bordered).font(.subheadline.bold())
  }
}

struct TimerWidget: Widget {
  var body: some WidgetConfiguration {
    ActivityConfiguration(for: CareTimer.self) { context in
      let timer = context.state
      VStack(spacing: 12) {
        HStack {
          Image(systemName: timer.symbol).font(.title2).foregroundStyle(.mint)
          VStack(alignment: .leading) {
            Text(timer.baby).font(.headline).lineLimit(1)
            Text(timer.title).font(.subheadline)
          }
          Spacer()
          timer.elapsed.font(.title2.bold()).multilineTextAlignment(.trailing)
        }
        timer.buttons
      }.padding().activityBackgroundTint(Color(red: 0.09, green: 0.17, blue: 0.19)).foregroundStyle(
        .white)
    } dynamicIsland: { context in
      let timer = context.state
      return DynamicIsland {
        DynamicIslandExpandedRegion(.leading) {
          Label(timer.title, systemImage: timer.symbol).foregroundStyle(.mint)
        }
        DynamicIslandExpandedRegion(.trailing) {
          timer.elapsed.frame(width: 92).multilineTextAlignment(.trailing)
        }
        DynamicIslandExpandedRegion(.bottom) {
          VStack {
            Text(timer.baby).lineLimit(1)
            timer.buttons
          }
        }
      } compactLeading: {
        HStack(spacing: 3) {
          Image(systemName: timer.symbol)
          if let side = timer.side { Text(side.prefix(1)) }
        }.foregroundStyle(.mint)
      } compactTrailing: {
        timer.elapsed.frame(width: 62)
      } minimal: {
        Image(systemName: timer.symbol).foregroundStyle(.mint)
      }
    }
  }
}

@main struct CareWidgets: WidgetBundle {
  var body: some Widget {
    TimerWidget()
    DayStatsWidget()
    TimerStarterWidget()
    if #available(iOS 18, *) {
      SleepControl()
      DiaperControl()
    }
  }
}

@available(iOS 18, *)
struct SleepControl: ControlWidget {
  var body: some ControlWidgetConfiguration {
    StaticControlConfiguration(kind: "app.bubsie.mobile.sleep") {
      ControlWidgetButton(action: QuickCare(sleep: true)) {
        Label("Start sleep", systemImage: "moon.fill")
      }
    }.displayName("Start sleep")
  }
}

@available(iOS 18, *)
struct DiaperControl: ControlWidget {
  var body: some ControlWidgetConfiguration {
    StaticControlConfiguration(kind: "app.bubsie.mobile.diaper") {
      ControlWidgetButton(action: QuickCare(sleep: false)) {
        Label("Wet diaper", systemImage: "drop.fill")
      }
    }.displayName("Log wet diaper")
  }
}
