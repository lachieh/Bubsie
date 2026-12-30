import UIKit

func registerPicker() {
  bubsie_register_picker { id, label, value, max in
    guard let label, let value else {
      bubsie_finish_picker(id, nil)
      return
    }
    let title = String(cString: label)
    let initial = String(cString: value)
    let latest = max.map { String(cString: $0) }
    Task { @MainActor in
      DateTimePicker.show(id: id, title: title, initial: initial, latest: latest)
    }
  }
}

private final class DateTimePicker: UIViewController, UIAdaptivePresentationControllerDelegate {
  private let picker = UIDatePicker()
  private let format = DateFormatter()
  private var request: Int64 = 0

  static func show(id: Int64, title: String, initial: String, latest: String?) {
    let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
      .first { $0.activationState == .foregroundActive }
    guard let root = scene?.keyWindow?.rootViewController, root.presentedViewController == nil else {
      bubsie_finish_picker(id, nil)
      return
    }
    let page = DateTimePicker()
    page.request = id
    page.title = title
    // The calendar needs the local day for its Today marker. Keep the time
    // wheels independent of daylight saving until Rune combines both values.
    let format = page.format
    format.locale = Locale(identifier: "en_US_POSIX")
    format.calendar = Calendar(identifier: .gregorian)
    format.timeZone = latest == nil ? TimeZone(secondsFromGMT: 0) : .current
    format.dateFormat = latest == nil ? "HH:mm" : "yyyy-MM-dd"
    guard let date = format.date(from: initial) else {
      bubsie_finish_picker(id, nil)
      return
    }
    let picker = page.picker
    picker.datePickerMode = latest == nil ? .time : .date
    picker.calendar = format.calendar
    picker.timeZone = format.timeZone
    picker.maximumDate = latest.flatMap { format.date(from: $0) }
    picker.date = date
    let navigation = UINavigationController(rootViewController: page)
    navigation.presentationController?.delegate = page
    navigation.sheetPresentationController?.detents = [
      .custom { _ in latest == nil ? 280 : 460 }, .large()
    ]
    root.present(navigation, animated: true)
  }

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    navigationItem.leftBarButtonItem = UIBarButtonItem(
      barButtonSystemItem: .cancel, target: self, action: #selector(cancel))
    navigationItem.rightBarButtonItem = UIBarButtonItem(
      barButtonSystemItem: .done, target: self, action: #selector(done))
    picker.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(picker)
    let safe = view.safeAreaLayoutGuide
    NSLayoutConstraint.activate([
      picker.centerXAnchor.constraint(equalTo: safe.centerXAnchor),
      picker.centerYAnchor.constraint(equalTo: safe.centerYAnchor),
      picker.widthAnchor.constraint(lessThanOrEqualTo: safe.widthAnchor),
      picker.heightAnchor.constraint(lessThanOrEqualTo: safe.heightAnchor),
    ])
    updateStyle()
  }

  override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
    super.traitCollectionDidChange(previousTraitCollection)
    updateStyle()
  }

  private func updateStyle() {
    picker.preferredDatePickerStyle =
      picker.datePickerMode == .date && traitCollection.verticalSizeClass != .compact
      ? .inline : .wheels
  }

  func presentationControllerDidDismiss(_ presentationController: UIPresentationController) {
    bubsie_finish_picker(request, nil)
  }

  @objc private func cancel() {
    dismiss(animated: true)
    bubsie_finish_picker(request, nil)
  }

  @objc private func done() {
    dismiss(animated: true)
    bubsie_finish_picker(request, format.string(from: picker.date))
  }
}
