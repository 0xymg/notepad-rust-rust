import AppKit

func acceptFiles(_ sender: NSDraggingInfo) -> Bool {
  let paths =
    (sender.draggingPasteboard.readObjects(
      forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []).map {
      $0.path
    }
  for path in paths { app.open(path) }
  return !paths.isEmpty
}
final class Surface: NSView {
  override var isFlipped: Bool { true }
  override func layout() {
    super.layout()
    app.layout()
  }
  override func viewDidChangeEffectiveAppearance() {
    super.viewDidChangeEffectiveAppearance()
    DispatchQueue.main.async { if app.ready { app.style() } }
  }
  override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation { .copy }
  override func performDragOperation(_ sender: NSDraggingInfo) -> Bool { acceptFiles(sender) }
}
final class Gutter: NSView {
  override var isFlipped: Bool { true }
  override func mouseDown(with event: NSEvent) {
    guard let d = app.active else { return }
    let pos = d.pad.characterIndexForInsertion(at: d.pad.convert(event.locationInWindow, from: nil))
    d.marks.formSymmetricDifference([d.line(pos)])
    needsDisplay = true
  }
  override func draw(_ rect: NSRect) {
    guard let d = app.active, let lm = d.pad.layoutManager, let tc = d.pad.textContainer else {
      return
    }
    let top = d.scroll.contentView.bounds.minY
    let visible = lm.glyphRange(forBoundingRect: d.pad.visibleRect, in: tc)
    let first = d.line(lm.characterRange(forGlyphRange: visible, actualGlyphRange: nil).location)
    for i in first..<d.starts.count {
      let pos = d.starts[i]
      let r =
        pos == d.ns.length
        ? lm.extraLineFragmentRect
        : lm.lineFragmentRect(forGlyphAt: lm.glyphIndexForCharacter(at: pos), effectiveRange: nil)
      let y = r.minY + d.pad.textContainerOrigin.y - top
      if y > bounds.height { break }
      let marked = d.marks.contains(i)
      let s = "\(i+1)" as NSString
      let a: [NSAttributedString.Key: Any] = [
        .font: NSFont.monospacedDigitSystemFont(ofSize: max(10, app.zoom - 1), weight: .regular),
        .foregroundColor: i == d.line(d.pad.selectedRange().location) ? d.theme.ink : d.theme.muted,
      ]
      s.draw(
        at: NSPoint(x: bounds.width - 10 - s.size(withAttributes: a).width, y: y + 1),
        withAttributes: a)
      if marked {
        d.theme.ink.setFill()
        NSBezierPath(ovalIn: NSRect(x: 5, y: y + 5, width: 6, height: 6)).fill()
      }
    }
  }
}
final class Tab: NSButton {
  override func mouseDown(with event: NSEvent) {
    guard let owner = window, app.docs.indices.contains(tag) else { return }
    let d = app.docs[tag]
    app.activate(d)
    while let e = owner.nextEvent(matching: [.leftMouseUp, .leftMouseDragged]) {
      if e.type == .leftMouseUp { break }
      let x = app.tabBody.convert(e.locationInWindow, from: nil).x
      let index = min(app.docs.count - 1, max(0, Int(x / app.tabWidth)))
      if let old = app.docs.firstIndex(of: d), old != index {
        app.docs.remove(at: old)
        app.docs.insert(d, at: index)
        app.tabs()
      }
    }
  }
}
class Icon: NSButton {
  var hover = false
  override func updateTrackingAreas() {
    super.updateTrackingAreas()
    for a in trackingAreas { removeTrackingArea(a) }
    addTrackingArea(
      NSTrackingArea(
        rect: bounds, options: [.activeInKeyWindow, .mouseEnteredAndExited], owner: self,
        userInfo: nil))
  }
  override func mouseEntered(with event: NSEvent) {
    hover = true
    needsDisplay = true
  }
  override func mouseExited(with event: NSEvent) {
    hover = false
    needsDisplay = true
  }
  override func draw(_ dirtyRect: NSRect) {
    if hover {
      NSColor.labelColor.withAlphaComponent(0.08).setFill()
      NSBezierPath(roundedRect: bounds, xRadius: 6, yRadius: 6).fill()
    }
    super.draw(dirtyRect)
  }
}
func icon(_ system: String, _ text: String, _ action: Selector, _ tag: Int = 0) -> NSButton {
  let b = Icon()
  b.isBordered = false
  b.image = NSImage(systemSymbolName: system, accessibilityDescription: text)?
    .withSymbolConfiguration(.init(pointSize: 13, weight: .regular))
  b.toolTip = text
  b.setAccessibilityLabel(text)
  b.action = action
  b.target = app
  b.tag = tag
  b.contentTintColor = .labelColor
  return b
}
final class Controller: NSObject, NSApplicationDelegate, NSWindowDelegate, NSTextViewDelegate {
  var window: NSWindow!
  let root = Surface(), tools = NSView(), strip = NSScrollView(), tabBody = NSView(),
    status = NSView(), gutter = Gutter(), border = NSView(), divider = NSView(), bottom = NSView(),
    bar = FindBar()
  let info = label(), position = label(), language = NSButton(), plus = iconLazy()
  var docs = [Document](), active: Document?, closed = [String](), pending = [String]()
  var ready = false, toolbar = true, recovery = true, number = 0, mode = "System",
    zoom: CGFloat = 13, tabWidth: CGFloat = 155
  var delayed: DispatchWorkItem?, highlightTask: DispatchWorkItem?, generation = 0,
    restoreError = false
  var theme: Theme {
    Theme(dark: window.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua)
  }
  func application(_ application: NSApplication, open urls: [URL]) {
    for u in urls where u.isFileURL { if ready { open(u.path) } else { pending.append(u.path) } }
  }
  func applicationDidFinishLaunching(_ note: Notification) {
    if ready { return }
    trace("menus")
    menus()
    trace("window")
    window = NSWindow(
      contentRect: NSMakeRect(0, 0, 1000, 685),
      styleMask: [.titled, .resizable, .closable, .miniaturizable], backing: .buffered, defer: false
    )
    window.minSize = NSSize(width: 470, height: 350)
    window.center()
    window.delegate = self
    window.titlebarSeparatorStyle = .none
    window.contentView = root
    root.registerForDraggedTypes([.fileURL])
    for view in [tools, strip, plus, status, gutter, border, divider, bottom, bar] {
      root.addSubview(view)
    }
    strip.documentView = tabBody
    strip.drawsBackground = false
    strip.hasHorizontalScroller = false
    DispatchQueue.main.async {
      for (i, c) in commands.enumerated() where !c.icon.isEmpty {
        let b = icon(c.icon, c.title, #selector(Controller.runCommand), i)
        self.tools.addSubview(b)
      }
      self.layout()
    }
    plus.target = self
    plus.action = #selector(newTab)
    plus.isBordered = false
    plus.image = NSImage(systemSymbolName: "plus", accessibilityDescription: "New Tab")
    plus.toolTip = "New Tab"
    language.isBordered = false
    language.font = .systemFont(ofSize: 12)
    language.target = self
    language.action = #selector(languageMenu)
    for view in [info, position, language] { status.addSubview(view) }
    bar.isHidden = true
    NotificationCenter.default.addObserver(
      self, selector: #selector(scrolled), name: NSView.boundsDidChangeNotification, object: nil)
    let files = CommandLine.arguments.dropFirst().filter {
      !$0.hasPrefix("-") && FileManager.default.fileExists(atPath: $0)
    }
    pending += files.map { URL(fileURLWithPath: $0).standardizedFileURL.path }
    ready = true
    trace("restore")
    restore()
    for p in pending { open(p) }
    trace("new")
    if active == nil { newTab() }
    trace("order")
    measure("window")
    window.makeKeyAndOrderFront(nil)
    NSApp.activate(ignoringOtherApps: true)
    window.makeFirstResponder(active?.pad)
    measure("focus")
    Timer.scheduledTimer(withTimeInterval: 5, repeats: true) { _ in app.checkpoint() }
    Timer.scheduledTimer(withTimeInterval: 2, repeats: true) { _ in app.watch() }
    runTests()
  }
  func windowShouldClose(_ sender: NSWindow) -> Bool {
    NSApp.terminate(nil)
    return false
  }
  func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
    if docs.contains(where: { $0.saving }) {
      warn("Wait for the save to finish.")
      return .terminateCancel
    }
    if !recovery && docs.contains(where: { $0.dirty })
      && choice("Discard all unsaved changes?", "Recovery is disabled.", ["Cancel", "Discard"]) != 1
    {
      return .terminateCancel
    }
    if recovery && !checkpoint(true) { return .terminateCancel }
    return .terminateNow
  }
  func undoManager(for view: NSTextView) -> UndoManager? { (view as? Pad)?.doc?.undo }
  @objc func scrolled(_ note: Notification) {
    if let d = active, let v = note.object as? NSClipView, v === d.scroll.contentView {
      gutter.needsDisplay = true
      highlight()
    }
  }
  func textDidChange(_ n: Notification) {
    guard let d = (n.object as? Pad)?.doc else { return }
    if d.ns.length > 0 && d.starts.count == 1 && d.ns.length > 262144 { d.wrap = false }
    d.pad.columns = []
    d.revision += 1
    if !d.dirty {
      d.dirty = true
      tabs()
    }
    delayed?.cancel()
    let job = DispatchWorkItem { app.checkpoint() }
    delayed = job
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.75, execute: job)
    update()
    highlight()
    if !bar.isHidden { bar.schedule() }
  }
  func textViewDidChangeSelection(_ n: Notification) {
    if let p = n.object as? Pad, let first = p.columns.first, first != p.selectedRange() {
      p.columns = []
    }
    update()
  }
  func update() {
    guard let d = active else { return }
    let r = d.pad.selectedRange()
    guard r.location <= d.ns.length else { return }
    let l = d.line(r.location)
    let local = r.location - d.starts[l]
    let col =
      local > 8192
      ? local + 1 : d.ns.substring(with: NSRange(location: d.starts[l], length: local)).count + 1
    position.stringValue =
      d.viewer
      ? "Byte \(d.offset) / \(d.size)  ·  Read only"
      : d.loading
        ? "Opening…" : "Ln \(l+1)   Col \(col)" + (r.length > 0 ? "   Sel \(r.length)" : "")
    language.title = d.language
    info.stringValue =
      (d.changed ? "Changed on disk   " : "") + (d.locked ? "Protected   " : "")
      + "Tab 4    \(d.eol)    \(d.encoding)"
    info.alignment = .right
    gutter.needsDisplay = true
    d.pad.needsDisplay = true
  }
  func style() {
    guard ready else { return }
    let t = theme
    window.backgroundColor = t.bg
    root.fill(t.bg)
    tools.fill(t.bg)
    status.fill(t.soft)
    tabBody.fill(t.soft)
    for edge in [divider, border, bottom] { edge.fill(t.line) }
    info.textColor = t.muted
    position.textColor = t.muted
    if let d = active, d.styledZoom != zoom || d.theme.dark != t.dark {
      d.styledZoom = zoom
      d.theme = t
      d.pad.backgroundColor = t.bg
      d.pad.textColor = t.ink
      d.scroll.backgroundColor = t.bg
      d.pad.insertionPointColor = t.ink
      d.pad.font = .monospacedSystemFont(ofSize: zoom, weight: .regular)
      let p = NSMutableParagraphStyle()
      p.tabStops = []
      p.defaultTabInterval = ("    " as NSString).size(withAttributes: [.font: d.pad.font!]).width
      d.pad.defaultParagraphStyle = p
      d.pad.typingAttributes = [.font: d.pad.font!, .foregroundColor: t.ink, .paragraphStyle: p]
    }
    tabs()
    layout()
    highlight()
    update()
  }
  func layout() {
    guard ready else { return }
    let w = root.bounds.width
    let h = root.bounds.height
    let y: CGFloat = toolbar ? 34 : 0
    tools.isHidden = !toolbar
    tools.frame = NSMakeRect(0, 0, w, y)
    var x: CGFloat = 8
    for b in tools.subviews {
      if ["Undo", "Find", "Command Palette"].contains(b.toolTip ?? "") { x += 12 }
      b.frame = NSMakeRect(x, 3, 28, 28)
      x += 30
    }
    border.frame = NSMakeRect(0, y - 1, w, 1)
    strip.frame = NSMakeRect(0, y, w - 35, 34)
    plus.frame = NSMakeRect(w - 32, y + 3, 28, 28)
    tabBody.frame.size = NSSize(width: max(w - 35, CGFloat(docs.count) * tabWidth), height: 34)
    divider.frame = NSMakeRect(0, y + 34, w, 1)
    let bh: CGFloat = bar.isHidden ? 0 : bar.height(w)
    bar.frame = NSMakeRect(0, y + 35, w, bh)
    status.frame = NSMakeRect(0, h - 25, w, 25)
    bottom.frame = NSMakeRect(0, h - 26, w, 1)
    position.frame = NSMakeRect(12, 5, w - 280, 16)
    language.frame = NSMakeRect(w - 110, 2, 100, 21)
    info.frame = NSMakeRect(max(174, w - 420), 5, min(w - 295, 300), 16)
    let gw: CGFloat = max(48, CGFloat(String(active?.starts.count ?? 1).count) * zoom * 0.65 + 24)
    gutter.frame = NSMakeRect(0, y + 35 + bh, gw, h - y - 61 - bh)
    let area = NSMakeRect(gw, gutter.frame.minY, w - gw, gutter.frame.height)
    if let d = active, d.scroll.frame != area {
      d.scroll.frame = area
      d.resize()
    }
  }
  func tabs() {
    tabBody.subviews = []
    for (i, d) in docs.enumerated() {
      let x = CGFloat(i) * tabWidth
      let t = Tab()
      t.frame = NSMakeRect(x, 0, tabWidth - 1, 34)
      t.tag = i
      t.isBordered = false
      t.alignment = .left
      t.font = .systemFont(ofSize: 12, weight: d === active ? .medium : .regular)
      t.title = "   " + (d.dirty ? "●  " : "") + d.title
      t.toolTip = d.path
      t.setAccessibilityLabel(d.title)
      t.target = self
      t.action = #selector(pickTab)
      t.cell?.lineBreakMode = .byTruncatingMiddle
      t.imagePosition = .noImage
      let bg = NSView(frame: t.frame)
      bg.fill(d === active ? theme.bg : theme.soft)
      tabBody.addSubview(bg)
      t.frame.size.width -= 26
      tabBody.addSubview(t)
      let b = icon("xmark", "Close Tab", #selector(closeTab), i)
      b.frame = NSMakeRect(x + tabWidth - 26, 6, 21, 21)
      b.image = b.image?.withSymbolConfiguration(.init(pointSize: 10, weight: .medium))
      tabBody.addSubview(b)
      let edge = NSView(frame: NSMakeRect(x + tabWidth - 1, 0, 1, 34))
      edge.fill(theme.line)
      tabBody.addSubview(edge)
    }
    window.title = (active?.title ?? name) + (active?.dirty == true ? " — Edited" : "")
  }
  @objc func pickTab(_ b: NSButton) { activate(docs[b.tag]) }
  @objc func closeTab(_ b: NSButton) { close(docs[b.tag]) }
  @objc func newTab() {
    number += 1
    let d = Document("Untitled \(number)")
    docs.append(d)
    activate(d)
  }
  func activate(_ d: Document) {
    active?.scroll.removeFromSuperview()
    active = d
    d.pad.delegate = self
    root.addSubview(d.scroll)
    style()
    if let i = docs.firstIndex(of: d) {
      tabBody.scrollToVisible(NSMakeRect(CGFloat(i) * tabWidth, 0, tabWidth, 34))
    }
    window.makeFirstResponder(d.pad)
    if !bar.isHidden {
      bar.selection = d.pad.selectedRange()
      bar.reset()
    }
    if d.lazy {
      d.lazy = false
      load(d)
    } else if d.scrollY > 0 {
      d.scroll.contentView.scroll(to: NSPoint(x: 0, y: d.scrollY))
      d.scrollY = 0
    }
  }
}
func iconLazy() -> NSButton { Icon() }
