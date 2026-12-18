import AppKit

final class FindBar: NSView, NSTextFieldDelegate {
  lazy var field = NSTextField()
  lazy var replacement = NSTextField()
  lazy var mode = NSPopUpButton()
  lazy var count = label()
  lazy var scope = NSPopUpButton()
  lazy var match = NSButton(checkboxWithTitle: "Aa", target: nil, action: nil)
  lazy var word = NSButton(checkboxWithTitle: "Word", target: nil, action: nil)
  var buttons = [NSButton](), ranges = [NSRange](), subs = [String](), selection = NSRange(),
    index = -1, job: DispatchWorkItem?, ticket = 0
  var replacing = false
  override var isFlipped: Bool { true }
  func setup() {
    isHidden = true
    field.placeholderString = "Find"
    field.delegate = self
    replacement.placeholderString = "Replace with"
    replacement.delegate = self
    mode.addItems(withTitles: ["Plain", "Escaped", "Regex"])
    scope.addItems(withTitles: ["File", "Selection", "Open Tabs", "Folder…"])
    for v in [field, replacement, mode, scope, match, word, count] as [NSControl] {
      addSubview(v)
      v.font = .systemFont(ofSize: 12)
    }
    for v in [mode, scope, match, word] as [NSControl] {
      v.target = self
      v.action = #selector(reset)
    }
    for (i, s) in ["↑", "↓", "All", "Mark", "✕", "Replace", "Replace All"].enumerated() {
      let b = NSButton(title: s, target: self, action: #selector(click))
      b.bezelStyle = .rounded
      b.controlSize = .small
      b.tag = i
      b.setAccessibilityLabel(
        ["Previous", "Next", "Find All", "Mark Lines", "Close", "Replace", "Replace All"][i])
      buttons.append(b)
      addSubview(b)
    }
  }
  func height(_ w: CGFloat) -> CGFloat { (w < 720 ? 66 : 34) + (replacing ? 32 : 0) }
  override func layout() {
    super.layout()
    guard !isHidden, buttons.count == 7 else { return }
    let w = bounds.width
    let narrow = w < 720
    let f = narrow ? w - 232 : w - 620
    field.frame = NSMakeRect(10, 6, f, 23)
    count.frame = NSMakeRect(16 + f, 9, 80, 17)
    for i in [0, 1, 4] { buttons[i].frame = NSMakeRect(w - [103, 72, 0, 0, 40][i], 4, 32, 26) }
    let x = narrow ? 8 : f + 90
    let y: CGFloat = narrow ? 36 : 4
    mode.frame = NSMakeRect(x, y, 93, 26)
    scope.frame = NSMakeRect(x + 95, y, 105, 26)
    match.frame = NSMakeRect(x + 204, y + 3, 45, 20)
    word.frame = NSMakeRect(x + 250, y + 3, 61, 20)
    buttons[2].frame = NSMakeRect(x + 311, y, 48, 26)
    buttons[3].frame = NSMakeRect(x + 360, y, 60, 26)
    replacement.frame = NSMakeRect(10, y + 34, w - 207, 23)
    buttons[5].frame = NSMakeRect(w - 193, y + 32, 85, 26)
    buttons[6].frame = NSMakeRect(w - 110, y + 32, 100, 26)
    for v in [replacement, buttons[5], buttons[6]] as [NSView] { v.isHidden = !replacing }
  }
  func show(_ replace: Bool) {
    if buttons.isEmpty { setup() }
    replacing = replace
    isHidden = false
    needsLayout = true
    app.layout()
    let d = app.active!
    selection = d.pad.selectedRange()
    if selection.length > 0 && selection.length < 256 {
      field.stringValue = d.ns.substring(with: selection)
    }
    window?.makeFirstResponder(field)
    field.selectText(nil)
    reset()
  }
  func stop() {
    ticket += 1
    app.generation += 1
    core("cancel", "", ["id": app.generation])
    job?.cancel()
  }
  func hide() {
    stop()
    isHidden = true
    app.layout()
    window?.makeFirstResponder(app.active?.pad)
  }
  func control(_ control: NSControl, textView: NSTextView, doCommandBy sel: Selector) -> Bool {
    if sel == #selector(cancelOperation(_:)) {
      hide()
      return true
    }
    if sel == #selector(insertNewline(_:)) {
      if control === replacement { replace(false) } else { jump(1) }
      return true
    }
    return false
  }
  @objc func click(_ b: NSButton) {
    switch b.tag {
    case 0: jump(-1)
    case 1: jump(1)
    case 2: all()
    case 3:
      if let d = app.active {
        for r in ranges { d.marks.insert(d.line(r.location)) }
        app.update()
      }
    case 4: hide()
    case 5: replace(false)
    default: replace(true)
    }
  }
  var args: Dict {
    [
      "query": field.stringValue, "mode": mode.titleOfSelectedItem!, "case": match.state == .on,
      "word": word.state == .on,
    ]
  }
  func controlTextDidChange(_ obj: Notification) { schedule() }
  func schedule() {
    stop()
    ranges = []
    let task = DispatchWorkItem { self.reset() }
    job = task
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.14, execute: task)
  }
  @objc func reset() {
    stop()
    ranges = []
    index = -1
    count.stringValue = ""
    guard let d = app.active, !field.stringValue.isEmpty else { return }
    if d.viewer {
      count.stringValue = "Literal ↵"
      return
    }
    if scope.indexOfSelectedItem >= 2 {
      count.stringValue = "All ↵"
      return
    }
    let r =
      scope.indexOfSelectedItem == 1
      ? NSIntersectionRange(selection, NSRange(location: 0, length: d.ns.length))
      : NSRange(location: 0, length: d.ns.length)
    var q = args
    q["text"] = d.ns.substring(with: r)
    if replacing { q["replacement"] = replacement.stringValue }
    let token = ticket
    let rev = d.revision
    let request = q
    count.stringValue = "…"
    worker.addOperation {
      let reply = core("find", "", request)
      DispatchQueue.main.async {
        guard token == self.ticket, app.active === d, d.revision == rev else { return }
        if let e = reply["error"] as? String {
          self.count.stringValue = "Error"
          self.count.toolTip = e
          return
        }
        let rows = reply["matches"] as! [[Any]]
        self.ranges = rows.map {
          NSRange(location: r.location + ($0[0] as! Int), length: $0[1] as! Int)
        }
        self.subs = rows.map { $0[2] as! String }
        self.count.stringValue = "\(rows.count) found"
      }
    }
  }
  func jump(_ direction: Int) {
    guard let d = app.active else { return }
    if isHidden {
      show(false)
      return
    }
    if d.viewer {
      stream(d)
      return
    }
    if scope.indexOfSelectedItem >= 2 {
      all()
      return
    }
    guard !ranges.isEmpty else { return }
    if index < 0 {
      let p = d.pad.selectedRange().location
      index =
        direction > 0
        ? (ranges.firstIndex { $0.location >= p } ?? 0)
        : (ranges.lastIndex { $0.location < p } ?? ranges.count - 1)
    } else {
      index = (index + direction + ranges.count) % ranges.count
    }
    d.goto(ranges[index])
    count.stringValue = "\(index+1) / \(ranges.count)"
  }
  func replace(_ all: Bool) {
    guard let d = app.active, d.pad.isEditable, !ranges.isEmpty else { return }
    if !all {
      if index < 0 || d.pad.selectedRange() != ranges[index] {
        jump(1)
        return
      }
      d.replace(ranges[index], subs[index])
      return
    }
    let r = NSUnionRange(ranges.first!, ranges.last!)
    let out = NSMutableString(string: d.ns.substring(with: r))
    for i in ranges.indices.reversed() {
      out.replaceCharacters(
        in: NSRange(location: ranges[i].location - r.location, length: ranges[i].length),
        with: subs[i])
    }
    d.replace(r, out as String)
  }
  func folder() {
    scope.selectItem(at: 3)
    window?.makeFirstResponder(field)
    reset()
  }
  func stream(_ d: Document) {
    stop()
    let token = ticket
    let query = field.stringValue
    let p = d.path
    let at = d.offset + d.ns.substring(to: NSMaxRange(d.pad.selectedRange())).utf8.count
    let id = app.generation
    count.stringValue = "Searching"
    worker.addOperation {
      let v = core("stream", p, ["query": query, "offset": at, "id": id])
      DispatchQueue.main.async {
        guard token == self.ticket, d === app.active else { return }
        if let off = v["offset"] as? Int, v["stamp"] as? String == d.stamp {
          app.load(d, offset: off, needle: query)
        } else {
          self.count.stringValue = "No match"
        }
      }
    }
  }
  func all() {
    if scope.indexOfSelectedItem == 3 {
      let p = NSOpenPanel()
      p.canChooseDirectories = true
      p.canChooseFiles = false
      guard p.runModal() == .OK, let path = p.url?.path else { return }
      stop()
      let id = app.generation
      let token = ticket
      let q = args.merging(["id": id]) { $1 }
      count.stringValue = "Searching"
      worker.addOperation {
        let reply = core("folder", path, q)
        DispatchQueue.main.async {
          guard self.ticket == token else { return }
          if let err = reply["error"] as? String {
            warn(err)
            return
          }
          let rows = reply["results"] as! [Dict]
          self.count.stringValue =
            "\(rows.count)" + (reply["limited"] as? Bool == true ? "+" : " found")
          app.pick(
            rows.map {
              "\(($0["path"] as! NSString).lastPathComponent)  \($0["line"]!)    \($0["preview"]!)"
            }
          ) { i in app.open(rows[i]["path"] as! String, line: rows[i]["line"] as! Int) }
        }
      }
      return
    }
    var items = [(Document, NSRange, String)]()
    for d in scope.indexOfSelectedItem == 2 ? app.docs : [app.active!]
    where !d.loading && !d.lazy && !d.viewer {
      var matches = ranges
      if scope.indexOfSelectedItem == 2 {
        let result = core("find", "", args.merging(["text": d.pad.string]) { $1 })
        if let e = result["error"] as? String {
          warn(e)
          return
        }
        matches = (result["matches"] as! [[Any]]).map {
          NSRange(location: $0[0] as! Int, length: $0[1] as! Int)
        }
      }
      for r in matches.prefix(500) {
        let line = d.line(r.location)
        let preview =
          d.ns.substring(
            with: NSRange(location: d.starts[line], length: min(120, d.ns.length - d.starts[line]))
          ).components(separatedBy: .newlines).first ?? ""
        items.append((d, r, "\(d.title)   \(line+1)    \(preview)"))
      }
    }
    app.pick(items.map { $0.2 }) { i in
      let (d, r, _) = items[i]
      app.activate(d)
      d.goto(r)
    }
  }
}
