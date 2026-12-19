import AppKit

typealias Dict = [String: Any]
@_silgen_name("rsp_call") private func call(_ p: UnsafePointer<CChar>) -> UnsafeMutablePointer<
  CChar
>
@_silgen_name("rsp_free") private func releaseReply(_ p: UnsafeMutablePointer<CChar>)
@discardableResult func core(_ op: String, _ path: String = "", _ args: Dict = [:]) -> Dict {
  var q = args
  q["op"] = op
  q["path"] = path
  do {
    let data = try JSONSerialization.data(withJSONObject: q, options: .withoutEscapingSlashes)
    let ptr = String(decoding: data, as: UTF8.self).withCString { call($0) }
    defer { releaseReply(ptr) }
    return try JSONSerialization.jsonObject(
      with: Data(bytesNoCopy: ptr, count: strlen(ptr), deallocator: .none)) as! Dict
  } catch { return ["error": error.localizedDescription] }
}

let env = ProcessInfo.processInfo.environment
let name =
  Bundle.main.object(forInfoDictionaryKey: "CFBundleName") as? String
  ?? ProcessInfo.processInfo.processName
let profile = URL(
  fileURLWithPath: env["RSPAD_PROFILE"] ?? NSHomeDirectory() + "/Library/Application Support/"
    + (Bundle.main.bundleIdentifier ?? "me.ymg.notepadrr.appkit"))
let worker: OperationQueue = {
  let q = OperationQueue()
  q.maxConcurrentOperationCount = 2
  return q
}()
let languages = [
  "Plain Text", "JSON", "Rust", "JavaScript", "TypeScript", "HTML", "CSS", "Python", "Markdown",
  "SQL", "YAML", "TOML", "Bash", "Swift",
]
let extensions = [
  "txt", "json", "rs", "js", "ts", "html", "css", "py", "md", "sql", "yaml", "toml", "sh", "swift",
]
let codecs = ["UTF-8", "UTF-8 BOM", "UTF-16 LE", "UTF-16 BE", "Windows-1254", "Windows-1252"]
func label(_ str: String = "", _ size: CGFloat = 12) -> NSTextField {
  let l = NSTextField(labelWithString: str)
  l.font = .systemFont(ofSize: size)
  l.lineBreakMode = .byTruncatingTail
  return l
}
func choice(_ title: String, _ message: String, _ buttons: [String], _ accessory: NSView? = nil)
  -> Int
{
  let alert = NSAlert()
  alert.messageText = title
  alert.informativeText = message
  for title in buttons {
    let b = alert.addButton(withTitle: title)
    if title == "Cancel" { b.keyEquivalent = "\u{1b}" }
  }
  alert.accessoryView = accessory
  if let field = accessory as? NSTextField { alert.window.initialFirstResponder = field }
  return alert.runModal().rawValue - 1000
}
func prompt(_ title: String, _ initial: String = "") -> String? {
  let field = NSTextField(string: initial)
  field.frame.size = NSSize(width: 310, height: 26)
  return choice(title, "", ["OK", "Cancel"], field) == 0 ? field.stringValue : nil
}
func warn(_ message: String) { _ = choice(name, message, ["OK"]) }
extension NSView {
  func fill(_ color: NSColor) {
    wantsLayer = true
    layer?.backgroundColor = color.cgColor
  }
}
struct Theme {
  let dark: Bool
  func color(_ light: Int, _ night: Int) -> NSColor {
    let n = dark ? night : light
    return NSColor(
      srgbRed: CGFloat(n >> 16) / 255, green: CGFloat((n >> 8) & 255) / 255,
      blue: CGFloat(n & 255) / 255, alpha: 1)
  }
  var bg: NSColor { color(0xffffff, 0x09090b) }
  var ink: NSColor { color(0x18181b, 0xfafafa) }
  var line: NSColor { color(0xe4e4e7, 0x27272a) }
  var soft: NSColor { color(0xf7f7f8, 0x141416) }
  var muted: NSColor { color(0x65656e, 0xa1a1aa) }
}
final class Pad: NSTextView {
  weak var doc: Document?
  // NSTextView collapses zero-width secondary selections. Keep their UTF-16 ranges only.
  var columns = [NSRange]()
  func setColumns(_ values: [NSValue]) {
    let sorted = values.map { $0.rangeValue }.sorted { $0.location < $1.location }
    var valid = [NSRange]()
    for r in sorted where NSMaxRange(r) <= (textStorage?.length ?? 0) {
      if let prev = valid.last, NSMaxRange(prev) > r.location || prev.location == r.location {
        continue
      }
      valid.append(r)
    }
    guard let first = valid.first else { return }
    setSelectedRange(first)
    columns = valid.count > 1 ? valid : []
    needsDisplay = true
  }
  override func keyDown(with event: NSEvent) {
    if !columns.isEmpty && [53, 123, 124, 125, 126].contains(event.keyCode) {
      columns = []
      needsDisplay = true
      if event.keyCode == 53 { return }
    }
    super.keyDown(with: event)
  }
  override func deleteBackward(_ sender: Any?) {
    guard let d = doc, !columns.isEmpty, isEditable else {
      super.deleteBackward(sender)
      return
    }
    let parts = columns.map { r -> NSValue in
      if r.length > 0 || r.location == 0 || d.starts[d.line(r.location)] == r.location {
        return NSValue(range: r)
      }
      return NSValue(range: d.ns.rangeOfComposedCharacterSequence(at: r.location - 1))
    }
    setColumns(parts)
    insertText("", replacementRange: selectedRange())
  }
  override func draw(_ dirtyRect: NSRect) {
    super.draw(dirtyRect)
    guard let lm = layoutManager, let tc = textContainer, let d = doc else { return }
    for r in columns.dropFirst() where NSMaxRange(r) <= d.ns.length {
      var rect = lm.boundingRect(
        forGlyphRange: lm.glyphRange(forCharacterRange: r, actualCharacterRange: nil), in: tc)
      if r.length == 0 {
        let last = r.location == d.ns.length
        if last && lm.extraLineFragmentRect.height > 0 {
          rect = lm.extraLineFragmentRect
          rect.origin.x = tc.lineFragmentPadding
        } else if d.ns.length > 0 {
          let g = lm.glyphIndexForCharacter(at: min(r.location, d.ns.length - 1))
          rect = lm.boundingRect(forGlyphRange: NSRange(location: g, length: 1), in: tc)
          if last { rect.origin.x = rect.maxX }
        }
        rect.size.width = 1.5
        insertionPointColor.setFill()
      } else {
        NSColor.selectedTextBackgroundColor.withAlphaComponent(0.55).setFill()
      }
      rect.offsetBy(dx: textContainerOrigin.x, dy: textContainerOrigin.y).fill()
    }
  }
  override var readablePasteboardTypes: [NSPasteboard.PasteboardType] {
    [.fileURL] + super.readablePasteboardTypes
  }
  override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
    if acceptFiles(sender) { return true }
    return super.performDragOperation(sender)
  }
  override func insertNewline(_ sender: Any?) {
    if let e = doc?.newline, e != "\n" {
      insertText(e, replacementRange: selectedRange())
    } else {
      super.insertNewline(sender)
    }
  }
  override func insertText(_ value: Any, replacementRange range: NSRange) {
    guard isEditable, columns.count > 1, !hasMarkedText(), let d = doc,
      let text = (value as? String) ?? (value as? NSAttributedString)?.string
    else {
      super.insertText(value, replacementRange: range)
      return
    }
    let ranges = columns
    columns = []
    let start = ranges[0].location
    let area = NSRange(location: start, length: NSMaxRange(ranges.last!) - start)
    let result = NSMutableString(string: d.ns.substring(with: area))
    for r in ranges.reversed() {
      result.replaceCharacters(
        in: NSRange(location: r.location - start, length: r.length), with: text)
    }
    setSelectedRange(area)
    d.replace(area, result as String)
    var delta = 0
    setColumns(
      ranges.map { r in
        let pos = r.location + delta + text.utf16.count
        delta += text.utf16.count - r.length
        return NSValue(range: NSRange(location: pos, length: 0))
      })
  }
  override func mouseDown(with event: NSEvent) {
    if event.modifierFlags.contains([.option, .shift]), isEditable, let d = doc {
      let origin = convert(event.locationInWindow, from: nil)
      let first = d.line(characterIndexForInsertion(at: origin))
      while let e = window?.nextEvent(matching: [.leftMouseUp, .leftMouseDragged]) {
        let point = convert(e.locationInWindow, from: nil)
        let last = d.line(characterIndexForInsertion(at: point))
        var selections = [NSValue]()
        for i in min(first, last)...max(first, last) {
          let p = d.starts[i]
          let lm = layoutManager!
          let row =
            p == d.ns.length
            ? lm.extraLineFragmentRect
            : lm.lineFragmentRect(forGlyphAt: lm.glyphIndexForCharacter(at: p), effectiveRange: nil)
          let y = row.midY + textContainerOrigin.y
          let a = characterIndexForInsertion(at: NSPoint(x: origin.x, y: y))
          let b = characterIndexForInsertion(at: NSPoint(x: point.x, y: y))
          selections.append(NSValue(range: NSRange(location: min(a, b), length: abs(b - a))))
        }
        setColumns(selections)
        if e.type == .leftMouseUp { break }
      }
      return
    }
    if event.modifierFlags.contains(.option), !event.modifierFlags.contains(.shift), isEditable {
      let pos = characterIndexForInsertion(at: convert(event.locationInWindow, from: nil))
      let all = Set(columns.map { $0.location } + [selectedRange().location, pos]).sorted()
      setColumns(all.map { NSValue(range: NSRange(location: $0, length: 0)) })
    } else {
      columns = []
      super.mouseDown(with: event)
    }
  }
  override func drawBackground(in rect: NSRect) {
    super.drawBackground(in: rect)
    guard let lm = layoutManager, let d = doc else { return }
    let pos = selectedRange().location
    let line =
      pos < lm.numberOfGlyphs && pos < (string as NSString).length
      ? lm.lineFragmentRect(forGlyphAt: lm.glyphIndexForCharacter(at: pos), effectiveRange: nil)
      : lm.extraLineFragmentRect
    if line.height > 0 {
      d.theme.soft.setFill()
      NSRect(x: 0, y: line.minY + textContainerOrigin.y, width: bounds.width, height: line.height)
        .fill()
    }
  }
}

final class Document: NSObject, NSTextStorageDelegate {
  let id: String
  var path = "", stamp = "", identity = "", encoding = "UTF-8", language = "Plain Text",
    title: String
  var lazy = false, cursor = 0, scrollY: CGFloat = 0
  var revision = 0, checkpoint = -1, request = 0, offset = 0, next = 0, size = 0
  var dirty = false, loading = false, viewer = false, locked = false, changed = false, wrap = false,
    saving = false
  var marks = Set<Int>(), starts = [0], newline = "\n", eol = "LF"
  var styledZoom: CGFloat = 0
  var theme = Theme(dark: false)
  var undo = UndoManager()
  let pad = Pad(frame: .init(x: 0, y: 0, width: 650, height: 500))
  let scroll = NSScrollView()
  var ns: NSString { pad.textStorage!.mutableString }
  init(_ title: String, id: String = UUID().uuidString) {
    self.title = title
    self.id = id
    super.init()
    pad.doc = self
    pad.isRichText = false
    pad.allowsUndo = true
    pad.isAutomaticQuoteSubstitutionEnabled = false
    pad.isAutomaticDashSubstitutionEnabled = false
    pad.isAutomaticTextReplacementEnabled = false
    pad.isContinuousSpellCheckingEnabled = false
    pad.isAutomaticSpellingCorrectionEnabled = false
    pad.isGrammarCheckingEnabled = false
    pad.isAutomaticLinkDetectionEnabled = false
    pad.isAutomaticTextCompletionEnabled = false
    pad.isVerticallyResizable = true
    pad.minSize = .zero
    pad.maxSize = NSSize(
      width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude)
    pad.textContainerInset = NSSize(width: 9, height: 11)
    pad.textStorage?.delegate = self
    scroll.hasVerticalScroller = true
    scroll.autohidesScrollers = true
    scroll.drawsBackground = true
    scroll.documentView = pad
    pad.registerForDraggedTypes([.fileURL, .string])
    pad.setAccessibilityLabel("Document text")
    resize()
  }
  func resize() {
    pad.isHorizontallyResizable = !wrap
    scroll.hasHorizontalScroller = !wrap
    pad.autoresizingMask = wrap ? [.width] : []
    pad.textContainer?.containerSize = NSSize(
      width: wrap ? max(60, scroll.contentSize.width - 18) : 1e8, height: 1e9)
    pad.textContainer?.widthTracksTextView = wrap
    pad.minSize = scroll.contentSize
    if wrap {
      pad.setFrameSize(scroll.contentSize)
    } else {
      pad.setFrameSize(
        NSSize(
          width: max(pad.frame.width, scroll.contentSize.width),
          height: max(pad.frame.height, scroll.contentSize.height)))
    }
    pad.sizeToFit()
  }
  func line(_ p: Int) -> Int {
    var l = 0
    var h = starts.count
    while l < h {
      let mid = (l + h) / 2
      if starts[mid] <= p { l = mid + 1 } else { h = mid }
    }
    return max(0, l - 1)
  }
  func goto(_ r: NSRange) {
    pad.setSelectedRange(r)
    pad.scrollRangeToVisible(r)
  }
  func setText(_ text: String) {
    pad.columns = []
    styledZoom = 0
    pad.string = text
    undo.removeAllActions()
    var found = Set<String>()
    newline = "\n"
    for i in starts.dropFirst().prefix(10000) {
      let sep =
        ns.character(at: i - 1) == 13
        ? "\r" : (i >= 2 && ns.character(at: i - 2) == 13 ? "\r\n" : "\n")
      if found.isEmpty { newline = sep }
      found.insert(sep)
    }
    eol = found.count > 1 ? "Mixed" : newline == "\r" ? "CR" : newline == "\r\n" ? "CRLF" : "LF"
  }
  func textStorage(
    _ storage: NSTextStorage, didProcessEditing mask: NSTextStorageEditActions, range: NSRange,
    changeInLength delta: Int
  ) {
    guard mask.contains(.editedCharacters) else { return }
    let full = storage.mutableString
    let from = line(max(0, range.location - 1))
    let to = min(starts.count, line(NSMaxRange(range) - delta + 1) + 1)
    let stop = to == starts.count ? full.length : starts[to] + delta
    var at = starts[from]
    var added = [Int]()
    while at < stop {
      var end = 0
      full.getLineStart(nil, end: &end, contentsEnd: nil, for: NSRange(location: at, length: 0))
      if end <= at { break }
      at = end
      if end < stop
        || (to == starts.count && end == full.length
          && [10, 13, 8232, 8233].contains(full.character(at: end - 1)))
      {
        added.append(end)
      }
    }
    if delta != 0 { for i in to..<starts.count { starts[i] += delta } }
    starts.replaceSubrange((from + 1)..<to, with: added)
  }
  func replace(_ r: NSRange, _ replacement: String) {
    pad.breakUndoCoalescing()
    guard pad.isEditable, pad.shouldChangeText(in: r, replacementString: replacement) else {
      return
    }
    pad.textStorage?.replaceCharacters(in: r, with: replacement)
    pad.didChangeText()
    pad.breakUndoCoalescing()
    goto(NSRange(location: r.location, length: (replacement as NSString).length))
  }
}
