import SwiftUI
import WidgetKit

extension Font {
  static func home(_ size: CGFloat, _ style: TextStyle = .caption) -> Font {
    .custom("PlusJakartaSans-Regular", size: size, relativeTo: style)
  }

  static func figure(_ size: CGFloat) -> Font {
    .custom("InstrumentSerif-Regular", size: size, relativeTo: .title2)
  }
}

struct HomePalette {
  let dark: Bool
  let fullColor: Bool

  private func color(_ light: Int, _ night: Int) -> Color {
    let rgb = dark ? night : light
    return Color(
      red: Double(rgb >> 16) / 255, green: Double(rgb >> 8 & 255) / 255,
      blue: Double(rgb & 255) / 255)
  }

  var linen: Color { color(0xFBF6EF, 0x191611) }
  var text: Color { fullColor ? color(0x28221E, 0xF2ECE7) : .primary }
  var olive: Color { fullColor ? color(0x645F35, 0xBDB588) : .primary.opacity(0.22) }
  var onOlive: Color { fullColor ? color(0xFFFFFF, 0x191611) : .primary }

  func wash(_ kind: HomeKind) -> Color {
    if !fullColor { return .primary.opacity(0.13) }
    switch kind {
    case .feed: return color(0xCDE7CE, 0x182B1B)
    case .sleep: return color(0xCBE3F4, 0x162834)
    case .diaper: return color(0xF1DFAF, 0x31270D)
    }
  }

  func ink(_ kind: HomeKind) -> Color {
    if !fullColor { return .primary }
    switch kind {
    case .feed: return color(0x39693F, 0x94C79B)
    case .sleep: return color(0x285D7E, 0x89C2E8)
    case .diaper: return color(0x775D13, 0xE2C36C)
    }
  }
}

// The app's summary shapes have different horizontal and vertical corner radii.
struct HomeBlob: Shape {
  let radii: [Double]

  func path(in rect: CGRect) -> Path {
    guard radii.count == 8 else { return Path(ellipseIn: rect) }
    let x = radii.prefix(4).map { $0 * rect.width }
    let y = radii.suffix(4).map { $0 * rect.height }
    let w = rect.width
    let h = rect.height
    // Cubic approximation of a quarter ellipse.
    let inset = 1 - 4 * (sqrt(2.0) - 1) / 3
    var p = Path()
    p.move(to: CGPoint(x: x[0], y: 0))
    p.addLine(to: CGPoint(x: w - x[1], y: 0))
    p.addCurve(
      to: CGPoint(x: w, y: y[1]), control1: CGPoint(x: w - x[1] * inset, y: 0),
      control2: CGPoint(x: w, y: y[1] * inset))
    p.addLine(to: CGPoint(x: w, y: h - y[2]))
    p.addCurve(
      to: CGPoint(x: w - x[2], y: h), control1: CGPoint(x: w, y: h - y[2] * inset),
      control2: CGPoint(x: w - x[2] * inset, y: h))
    p.addLine(to: CGPoint(x: x[3], y: h))
    p.addCurve(
      to: CGPoint(x: 0, y: h - y[3]), control1: CGPoint(x: x[3] * inset, y: h),
      control2: CGPoint(x: 0, y: h - y[3] * inset))
    p.addLine(to: CGPoint(x: 0, y: y[0]))
    p.addCurve(
      to: CGPoint(x: x[0], y: 0), control1: CGPoint(x: 0, y: y[0] * inset),
      control2: CGPoint(x: x[0] * inset, y: 0))
    p.closeSubpath()
    return p.offsetBy(dx: rect.minX, dy: rect.minY)
  }
}

// SwiftUI paths matching the 24-point care icons in icon-paths.json.
struct HomeIcon: View {
  let kind: HomeKind
  let size: CGFloat

  private var outline: Path {
    var p = Path()
    switch kind {
    case .diaper:
      p.move(to: CGPoint(x: 3, y: 10.3))
      p.addLine(to: CGPoint(x: 3, y: 7))
      p.addQuadCurve(to: CGPoint(x: 4.5, y: 5.5), control: CGPoint(x: 3, y: 5.5))
      p.addLine(to: CGPoint(x: 19.5, y: 5.5))
      p.addQuadCurve(to: CGPoint(x: 21, y: 7), control: CGPoint(x: 21, y: 5.5))
      p.addLine(to: CGPoint(x: 21, y: 10.3))
      p.addCurve(
        to: CGPoint(x: 15.6, y: 16.9), control1: CGPoint(x: 18, y: 10.9),
        control2: CGPoint(x: 16.1, y: 13.1))
      p.addCurve(
        to: CGPoint(x: 8.4, y: 16.9), control1: CGPoint(x: 15.1, y: 20.4),
        control2: CGPoint(x: 8.9, y: 20.4))
      p.addCurve(
        to: CGPoint(x: 3, y: 10.3), control1: CGPoint(x: 7.9, y: 13.1),
        control2: CGPoint(x: 6, y: 10.9))
      p.move(to: CGPoint(x: 3, y: 8))
      p.addLine(to: CGPoint(x: 6, y: 8))
      p.move(to: CGPoint(x: 18, y: 8))
      p.addLine(to: CGPoint(x: 21, y: 8))
    case .feed:
      p.move(to: CGPoint(x: 10.2, y: 6))
      p.addArc(
        center: CGPoint(x: 12, y: 4.7), radius: 1.8, startAngle: .degrees(180),
        endAngle: .degrees(360), clockwise: false)
      p.addLine(to: CGPoint(x: 13.8, y: 6))
      p.move(to: CGPoint(x: 8.4, y: 6.2))
      p.addLine(to: CGPoint(x: 15.6, y: 6.2))
      p.move(to: CGPoint(x: 9.2, y: 6.2))
      p.addCurve(
        to: CGPoint(x: 7, y: 11.5), control1: CGPoint(x: 9.2, y: 9.5),
        control2: CGPoint(x: 7, y: 8.5))
      p.addLine(to: CGPoint(x: 7, y: 18))
      p.addQuadCurve(to: CGPoint(x: 10, y: 21), control: CGPoint(x: 7, y: 21))
      p.addLine(to: CGPoint(x: 14, y: 21))
      p.addQuadCurve(to: CGPoint(x: 17, y: 18), control: CGPoint(x: 17, y: 21))
      p.addLine(to: CGPoint(x: 17, y: 11.5))
      p.addCurve(
        to: CGPoint(x: 14.8, y: 6.2), control1: CGPoint(x: 17, y: 8.5),
        control2: CGPoint(x: 14.8, y: 9.5))
      p.move(to: CGPoint(x: 7, y: 14.5))
      p.addLine(to: CGPoint(x: 10.4, y: 14.5))
    case .sleep:
      p.move(to: CGPoint(x: 20.4, y: 14.1))
      p.addCurve(
        to: CGPoint(x: 9.9, y: 3.6), control1: CGPoint(x: 16, y: 28), control2: CGPoint(x: -4, y: 8)
      )
      p.addCurve(
        to: CGPoint(x: 20.4, y: 14.1), control1: CGPoint(x: 7, y: 10.4),
        control2: CGPoint(x: 13.6, y: 17))
    }
    return p.applying(CGAffineTransform(scaleX: size / 24, y: size / 24))
  }

  var body: some View {
    outline.stroke(
      style: StrokeStyle(lineWidth: size * 1.75 / 24, lineCap: .round, lineJoin: .round)
    )
    .frame(width: size, height: size)
    .accessibilityHidden(true)
  }
}
