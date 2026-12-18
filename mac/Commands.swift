import AppKit

struct Command {
  let group: String, title: String, key: String, mods: NSEvent.ModifierFlags, icon: String,
    action: () -> Void
  init(
    _ g: String, _ t: String, _ k: String = "", _ m: NSEvent.ModifierFlags = .command,
    _ i: String = "", _ f: @escaping () -> Void
  ) {
    group = g
    title = t
    key = k
    mods = m
    icon = i
    action = f
  }
}
let shift: NSEvent.ModifierFlags = [.command, .shift]
let alt: NSEvent.ModifierFlags = [.command, .option]
let commands: [Command] = {
  var c: [Command] = [
    Command(name, "Settings…", ",") { app.settingsMenu() },
    Command(name, "Hide " + name, "h") { NSApp.hide(nil) },
    Command(name, "Quit " + name, "q") { NSApp.terminate(nil) },
    Command("File", "New Tab", "n", .command, "doc.badge.plus") { app.newTab() },
    Command("File", "Open…", "o", .command, "folder") {
      let p = NSOpenPanel()
      p.allowsMultipleSelection = true
      if p.runModal() == .OK { for url in p.urls { app.open(url.path) } }
    },
    Command("File", "Save", "s", .command, "square.and.arrow.down") { app.save(app.active!) },
    Command("File", "Save As…", "s", shift) { app.save(app.active!, asCopy: true) },
    Command("File", "Reload from Disk") { app.reload("") },
    Command("File", "Close Tab", "w") { app.close(app.active!) },
    Command("File", "Reopen Closed Tab", "t", shift) {
      if let p = app.closed.popLast() { app.open(p) }
    },
    Command("Edit", "Undo", "z", .command, "arrow.uturn.backward") { app.undoAction(false) },
    Command("Edit", "Redo", "z", shift, "arrow.uturn.forward") { app.undoAction(true) },
    Command("Edit", "Cut", "x") { NSApp.sendAction(#selector(NSText.cut(_:)), to: nil, from: nil) },
    Command("Edit", "Copy", "c") {
      NSApp.sendAction(#selector(NSText.copy(_:)), to: nil, from: nil)
    },
    Command("Edit", "Paste", "v") {
      NSApp.sendAction(#selector(NSText.paste(_:)), to: nil, from: nil)
    },
    Command("Edit", "Select All", "a") {
      NSApp.sendAction(#selector(NSText.selectAll(_:)), to: nil, from: nil)
    },
    Command("Search", "Find", "f", .command, "magnifyingglass") { app.bar.show(false) },
    Command("Search", "Replace", "f", alt, "arrow.triangle.2.circlepath") { app.bar.show(true) },
    Command("Search", "Find Next", "g") { app.bar.jump(1) },
    Command("Search", "Find Previous", "g", shift) { app.bar.jump(-1) },
    Command("Search", "Find in Folder…", "f", shift) {
      app.bar.show(false)
      app.bar.folder()
    },
    Command("Search", "Go to Line…", "g", .control) {
      if let n = Int(prompt("Go to line") ?? "") { app.go(app.active!, n) }
    },
    Command("View", "Command Palette", "p", shift, "command") {
      app.pick(commands.map { $0.group + "   ›   " + $0.title }) { commands[$0].action() }
    },
    Command("View", "Toggle Toolbar") {
      app.toolbar.toggle()
      app.layout()
      app.prefs()
    },
    Command("View", "Toggle Word Wrap", "w", alt, "text.word.spacing") {
      let d = app.active!
      d.wrap.toggle()
      d.resize()
    },
    Command("View", "Show Whitespace") {
      let m = app.active!.pad.layoutManager!
      m.showsInvisibleCharacters.toggle()
    },
    Command("View", "Zoom In", "=") {
      app.zoom = min(40, app.zoom + 1)
      app.style()
      app.prefs()
    },
    Command("View", "Zoom Out", "-") {
      app.zoom = max(9, app.zoom - 1)
      app.style()
      app.prefs()
    },
    Command("View", "Next Tab", "\t", .control) { app.cycle(1) },
    Command("View", "Previous Tab", "\t", [.control, .shift]) { app.cycle(-1) },
    Command("View", "Language…") { app.languageMenu() },
    Command("View", "Previous Page", "[", .command, "chevron.left") { app.page(-1) },
    Command("View", "Next Page", "]", .command, "chevron.right") { app.page(1) },
    Command("View", "Jump to End", "e", shift) { app.page(2) },
    Command("View", "Jump to Start", "b", shift) { app.page(0) },
  ]
  for s in ["System", "Light", "Dark"] {
    c.append(
      Command("View", s + " Appearance") {
        app.mode = s
        app.appearance()
        app.style()
        app.prefs()
      })
  }
  for s in codecs {
    c.append(Command("Encoding", "Reopen with " + s) { app.reload(s) })
    c.append(
      Command("Encoding", "Convert to " + s) {
        let d = app.active!
        if d.pad.isEditable && d.encoding != s {
          d.encoding = s
          d.dirty = true
          d.revision += 1
          app.tabs()
          app.update()
        }
      })
  }
  for (s, k) in [
    ("Duplicate Lines", "d"), ("Move Lines Up", ""), ("Move Lines Down", ""), ("Join Lines", "j"),
    ("Sort Lines", ""), ("Remove Duplicate Lines", ""), ("Trim Trailing Whitespace", ""),
    ("Tabs to Spaces", ""), ("Spaces to Tabs", ""), ("Toggle Line Comments", "/"),
    ("Insert Column…", ""), ("Number Column…", ""), ("Toggle Bookmark", "b"), ("Next Bookmark", ""),
    ("Previous Bookmark", ""), ("Copy Marked Lines", ""), ("Delete Marked Lines", ""),
    ("Match Bracket", ""),
  ] {
    c.append(Command("Lines", s, k) { app.transform(s) })
  }
  return c
}()
extension Controller {
  func menus() {
    let menu = NSMenu()
    for (i, c) in commands.enumerated() {
      if menu.item(withTitle: c.group) == nil {
        let item = NSMenuItem(title: c.group, action: nil, keyEquivalent: "")
        menu.addItem(item)
        item.submenu = NSMenu(title: c.group)
      }
      let item = NSMenuItem(title: c.title, action: #selector(runCommand), keyEquivalent: c.key)
      item.target = self
      item.tag = i
      item.keyEquivalentModifierMask = c.mods
      menu.item(withTitle: c.group)!.submenu!.addItem(item)
    }
    NSApp.mainMenu = menu
  }
  @objc func runCommand(_ sender: AnyObject) { if active != nil { commands[sender.tag].action() } }
  func cycle(_ step: Int) {
    activate(docs[(docs.firstIndex(of: active!)! + docs.count + step) % docs.count])
  }
  func undoAction(_ redo: Bool) {
    let u = window.firstResponder?.undoManager
    if redo { u?.redo() } else { u?.undo() }
  }
  func reload(_ codec: String) {
    guard let d = active, !d.path.isEmpty, !d.saving else { return }
    if d.dirty
      && choice(
        "Reload from disk?", "Your edits will be discarded after a successful reload.",
        ["Cancel", "Reload"]) != 1
    {
      return
    }
    load(d, encoding: codec)
  }
  func go(_ d: Document, _ n: Int) {
    d.goto(NSRange(location: d.starts[min(max(0, n - 1), d.starts.count - 1)], length: 0))
  }
  func page(_ dir: Int) {
    let d = active!
    if !d.viewer {
      if dir == 2 || dir == 0 {
        go(d, dir == 2 ? d.starts.count : 1)
      } else if dir > 0 {
        d.pad.pageDown(nil)
      } else {
        d.pad.pageUp(nil)
      }
      return
    }
    if dir == 1 && d.next >= d.size { return }
    load(
      d,
      offset: dir == 2
        ? max(0, d.size - 65536) : dir == 0 ? 0 : dir == 1 ? d.next : max(0, d.offset - 65536))
  }
  func appearance() {
    window.appearance =
      mode == "Dark"
      ? NSAppearance(named: .darkAqua) : mode == "Light" ? NSAppearance(named: .aqua) : nil
  }
  func settingsMenu() {
    pick([
      "Appearance    " + mode, "Toolbar    " + (toolbar ? "Shown" : "Hidden"),
      "Draft recovery    " + (recovery ? "On" : "Off"), "Clear recovery history…",
    ]) { i in
      switch i {
      case 0:
        self.pick(["System", "Light", "Dark"]) {
          self.mode = ["System", "Light", "Dark"][$0]
          self.appearance()
          self.style()
          self.prefs()
        }
      case 1:
        self.toolbar.toggle()
        self.layout()
      case 2:
        self.recovery.toggle()
        if self.recovery { self.checkpoint() }
      default: self.clearHistory()
      }
      self.prefs()
    }
  }
  @objc func languageMenu() {
    pick(languages) { i in
      self.active!.language = languages[i]
      self.update()
      self.highlight()
    }
  }
  func pick(_ rows: [String], _ action: @escaping (Int) -> Void) {
    if rows.isEmpty {
      warn("No results")
      return
    }
    let list = Picker(rows)
    if choice("Select", "", ["Choose", "Cancel"], list) == 0, let i = list.selection { action(i) }
    window.makeFirstResponder(active?.pad)
  }
}
final class Picker: NSView, NSTableViewDelegate, NSTableViewDataSource, NSSearchFieldDelegate {
  let rows: [String], field = NSSearchField(), table = NSTableView()
  var filtered = [Int]()
  var selection: Int? {
    filtered.indices.contains(table.selectedRow) ? filtered[table.selectedRow] : nil
  }
  init(_ rows: [String]) {
    self.rows = rows
    super.init(frame: NSMakeRect(0, 0, 410, 300))
    field.frame = NSMakeRect(0, 272, 410, 26)
    field.delegate = self
    field.placeholderString = "Filter…"
    addSubview(field)
    let scroll = NSScrollView(frame: NSMakeRect(0, 0, 410, 265))
    scroll.hasVerticalScroller = true
    let col = NSTableColumn(identifier: .init("value"))
    col.width = 390
    table.addTableColumn(col)
    table.headerView = nil
    table.rowHeight = 24
    table.dataSource = self
    table.delegate = self
    table.doubleAction = #selector(done)
    table.target = self
    scroll.documentView = table
    addSubview(scroll)
    filter()
  }
  required init?(coder: NSCoder) { fatalError() }
  override func viewDidMoveToWindow() {
    DispatchQueue.main.async { self.window?.makeFirstResponder(self.field) }
  }
  func filter() {
    filtered = rows.indices.filter {
      field.stringValue.isEmpty || rows[$0].localizedCaseInsensitiveContains(field.stringValue)
    }
    table.reloadData()
    if !filtered.isEmpty { table.selectRowIndexes([0], byExtendingSelection: false) }
  }
  func controlTextDidChange(_ obj: Notification) { filter() }
  func numberOfRows(in tableView: NSTableView) -> Int { filtered.count }
  func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView?
  { label(rows[filtered[row]], 13) }
  @objc func done() { NSApp.stopModal(withCode: .alertFirstButtonReturn) }
  func control(_ control: NSControl, textView: NSTextView, doCommandBy sel: Selector) -> Bool {
    if sel == #selector(insertNewline(_:)) {
      done()
      return true
    }
    if sel == #selector(moveDown(_:)) || sel == #selector(moveUp(_:)) {
      let n = table.selectedRow + (sel == #selector(moveDown(_:)) ? 1 : -1)
      if filtered.indices.contains(n) {
        table.selectRowIndexes(IndexSet(integer: n), byExtendingSelection: false)
        table.scrollRowToVisible(n)
      }
      return true
    }
    return false
  }
}
