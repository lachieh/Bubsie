import SwiftUI
import WidgetKit

extension HomeEntry: TimelineEntry {}

private struct HomeProvider: TimelineProvider {
  func placeholder(in context: Context) -> HomeEntry { HomeEntry(date: Date()) }

  func getSnapshot(in context: Context, completion: @escaping (HomeEntry) -> Void) {
    let now = Date()
    if context.isPreview {
      completion(.example(at: now))
    } else {
      completion(HomeStore.current(at: now)?.entries(at: now).first ?? HomeEntry(date: now))
    }
  }

  func getTimeline(in context: Context, completion: @escaping (Timeline<HomeEntry>) -> Void) {
    let now = Date()
    guard let record = HomeStore.current(at: now) else {
      // A protected file may be temporarily unreadable while locked.
      completion(Timeline(entries: [HomeEntry(date: now)], policy: HomeStore.retryPolicy(at: now)))
      return
    }
    completion(Timeline(entries: record.entries(at: now), policy: .atEnd))
  }
}

struct DayStatsWidget: Widget {
  var body: some WidgetConfiguration {
    StaticConfiguration(kind: HomeStore.stats, provider: HomeProvider()) { entry in
      HomeWidgetView(entry: entry, starter: false)
    }
    .configurationDisplayName("Day stats")
    .description("See today's feeds, sleep and diapers. The large widget also has care buttons.")
    .supportedFamilies([.systemSmall, .systemMedium, .systemLarge])
    .disfavoredLocations(
      [.standBy, .iPhoneWidgetsOnMac], for: [.systemSmall, .systemMedium, .systemLarge]
    )
    .contentMarginsDisabled()
  }
}

struct TimerStarterWidget: Widget {
  var body: some WidgetConfiguration {
    StaticConfiguration(kind: HomeStore.starter, provider: HomeProvider()) { entry in
      HomeWidgetView(entry: entry, starter: true)
    }
    .configurationDisplayName("Timer starter")
    .description("Start or finish a feed or sleep, or log a diaper for the selected baby.")
    .supportedFamilies([.systemMedium])
    .disfavoredLocations([.standBy, .iPhoneWidgetsOnMac], for: [.systemMedium])
    .contentMarginsDisabled()
  }
}

struct HomeWidgetView: View {
  @Environment(\.widgetFamily) private var family
  @Environment(\.colorScheme) private var scheme
  @Environment(\.widgetRenderingMode) private var mode
  @Environment(\.redactionReasons) private var redaction
  let entry: HomeEntry
  let starter: Bool

  private var colors: HomePalette {
    HomePalette(dark: scheme == .dark, fullColor: mode == .fullColor)
  }

  var body: some View {
    Group {
      if let day = entry.content, !redaction.contains(.privacy) {
        VStack(spacing: family == .systemLarge ? 12 : 6) {
          HStack {
            Text(day.baby).font(.home(14, .subheadline).bold()).truncationMode(.tail)
            Spacer(minLength: 4)
            if !starter {
              Text("Today").font(.home(12)).opacity(0.8)
            }
          }.padding(.horizontal, 5)
          if !starter {
            DayStats(day: day, small: family == .systemSmall, colors: colors)
          }
          if family == .systemLarge {
            HStack {
              Text("Quick log").font(.home(14, .subheadline).bold())
              Spacer()
            }.padding(.horizontal, 5)
          }
          if starter || family == .systemLarge {
            HStack(spacing: 7) {
              ForEach(day.actions, id: \.kind) { action in
                CareButton(action: action, day: day, colors: colors)
              }
            }
          }
        }
        .lineLimit(1)
        .minimumScaleFactor(0.72)
        .padding(.horizontal, 10)
        .padding(.vertical, 10)
        .privacySensitive()
      } else {
        VStack(spacing: 6) {
          HStack(spacing: 7) {
            ForEach(HomeKind.allCases, id: \.self) { kind in
              HomeIcon(kind: kind, size: 20)
                .foregroundStyle(colors.ink(kind))
                .padding(6).background(colors.wash(kind), in: Circle())
            }
          }
          Text("Open Bubsie").font(.home(15, .subheadline).bold())
          Text("Refresh the selected baby’s logs.").font(.home(12))
            .multilineTextAlignment(.center)
        }.padding(10)
      }
    }
    .foregroundStyle(colors.text)
    .dynamicTypeSize(...DynamicTypeSize.xLarge)
    .containerBackground(for: .widget) { colors.linen }
  }
}

private struct DayStats: View {
  let day: HomeEntry.Content
  let small: Bool
  let colors: HomePalette

  var body: some View {
    let layout = small ? AnyLayout(VStackLayout(spacing: 4)) : AnyLayout(HStackLayout(spacing: 5))
    layout {
      ForEach(day.stats, id: \.kind) { stat in
        Group {
          if small {
            HStack(spacing: 3) {
              HomeIcon(kind: stat.kind, size: 16).foregroundStyle(colors.ink(stat.kind))
                .overlay(alignment: .topTrailing) {
                  if stat.running {
                    Circle().fill(colors.ink(stat.kind)).frame(width: 5, height: 5)
                  }
                }
              Text(stat.title).font(.home(11)).fixedSize()
              Spacer(minLength: 0)
              Text(stat.value).font(.figure(19)).minimumScaleFactor(0.6)
            }
            .padding(.horizontal, 8)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(colors.wash(stat.kind), in: Capsule())
          } else {
            let radii = day.shapes.indices.contains(stat.shape) ? day.shapes[stat.shape] : []
            VStack(spacing: 2) {
              Text(stat.value).font(.figure(25)).invalidatableContent()
              Text(stat.title.uppercased()).font(.home(11).weight(.semibold)).tracking(0.6)
              if let since = stat.since {
                HStack(spacing: 3) {
                  if stat.running {
                    Circle().fill(colors.ink(stat.kind)).frame(width: 6, height: 6)
                  }
                  Text(since).font(.home(12).weight(.semibold))
                }.padding(.top, 2)
              }
              if let detail = stat.detail {
                Text(detail).font(.home(11)).opacity(0.86)
              }
            }
            .padding(.horizontal, 8)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(colors.wash(stat.kind), in: HomeBlob(radii: radii))
          }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(stat.spoken)
      }
    }
  }
}

private struct CareButton: View {
  let action: HomeButton
  let day: HomeEntry.Content
  let colors: HomePalette

  private var verb: String {
    if action.start != nil { return "Finish" }
    return action.instant ? "Log" : "Start"
  }

  private var description: String {
    if action.command == nil && !day.revision.isEmpty {
      return "Check \(action.name.lowercased()) for \(day.baby) in Bubsie"
    }
    let variant = action.start == nil ? ", \(action.variant)" : ""
    return "\(verb) \(action.name.lowercased())\(variant), for \(day.baby)"
  }

  var body: some View {
    let shape = RoundedRectangle(cornerRadius: 18, style: .continuous)
    let active = action.start != nil
    let icon = HomeIcon(kind: action.kind, size: active ? 16 : 28)
      .foregroundStyle(colors.ink(action.kind)).widgetAccentable()
    Button(intent: HomeCareIntent(action.command ?? "", revision: day.revision)) {
      VStack(spacing: active ? 4 : 5) {
        if let start = action.start {
          HStack(spacing: 3) {
            icon
            Text(action.paused == nil ? action.running : "Paused").font(.home(12).bold())
          }
          Group {
            if let elapsed = action.paused {
              Text(Duration.seconds(elapsed).formatted(.time(pattern: .hourMinuteSecond)))
            } else {
              Text(start, style: .timer)
            }
          }
          .font(.system(.title3, design: .rounded, weight: .medium))
          .monospacedDigit().multilineTextAlignment(.center)
          Text(action.command != nil || day.revision.isEmpty ? "Done" : "Review")
            .font(.home(14, .subheadline).bold())
            .frame(maxWidth: .infinity, minHeight: 32)
            .foregroundStyle(colors.onOlive)
            .background(colors.olive, in: RoundedRectangle(cornerRadius: 13, style: .continuous))
        } else {
          icon
          Text(action.name).font(.home(16, .body).bold())
          Text(action.variant).font(.home(12))
        }
      }
      .padding(6)
      .frame(maxWidth: .infinity, maxHeight: .infinity)
      .background(active ? colors.text.opacity(0.04) : colors.wash(action.kind), in: shape)
      .overlay(shape.strokeBorder(colors.ink(action.kind).opacity(0.55), lineWidth: 1.5))
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .disabled(action.command == nil && !day.revision.isEmpty)
    .accessibilityLabel(description)
    .accessibilityHint("Bubsie checks the current log first.")
  }
}

// Gallery data never comes from the shared container and has no commands.
extension HomeEntry {
  static func example(at now: Date) -> HomeEntry {
    let stats = [
      HomeStat(
        kind: .feed, shape: 0, title: "Fed", value: "170 ml", since: "18m ago",
        detail: "90 ml · Bottle", running: false, spoken: "Fed 170 milliliters"),
      HomeStat(
        kind: .sleep, shape: 1, title: "Sleep", value: "3h 23m", since: "asleep now", detail: nil,
        running: true, spoken: "Sleep 3 hours and 23 minutes, asleep now"),
      HomeStat(
        kind: .diaper, shape: 2, title: "Diapers", value: "2", since: "51m ago", detail: "Wet",
        running: false, spoken: "2 diapers"),
    ]
    let actions = [
      HomeButton(
        kind: .feed, name: "Feed", variant: "Breast · Right", instant: false, running: "Feeding",
        start: nil, paused: nil, command: nil),
      HomeButton(
        kind: .sleep, name: "Sleep", variant: "Crib", instant: false, running: "Asleep",
        start: now.addingTimeInterval(-1458), paused: nil, command: nil),
      HomeButton(
        kind: .diaper, name: "Diaper", variant: "Wet", instant: true, running: "", start: nil,
        paused: nil, command: nil),
    ]
    return HomeEntry(
      date: now,
      content: .init(revision: "", baby: "Olive", stats: stats, actions: actions, shapes: []))
  }
}
