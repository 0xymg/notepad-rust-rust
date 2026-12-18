import AppKit

let fm = FileManager.default
let session = profile.appendingPathComponent("session-v1.json")
let history = profile.appendingPathComponent("drafts")
let settings = profile.appendingPathComponent("settings-v1.json")
func readJSON(_ url: URL) -> Dict? {
  guard let data = try? Data(contentsOf: url) else { return nil }
  return (try? JSONSerialization.jsonObject(with: data)) as? Dict
}
func atomic(_ v: Dict, _ url: URL) throws {
  let data = try JSONSerialization.data(withJSONObject: v)
  try data.write(to: url, options: .atomic)
  try fm.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
}
extension Controller {
  func open(_ path: String, line: Int = 0) {
    let info = core("stat", path)
    if let d = docs.first(where: {
      $0.path == path || (!$0.identity.isEmpty && $0.identity == info["identity"] as? String)
    }) {
      activate(d)
      if line > 0 { go(d, line) }
      return
    }
    let d = Document((path as NSString).lastPathComponent)
    d.path = path
    d.identity = info["identity"] as? String ?? ""
    d.language =
      languages[extensions.firstIndex(of: (path as NSString).pathExtension.lowercased()) ?? 0]
    docs.append(d)
    activate(d)
    load(d, line: line)
  }
  func load(
    _ d: Document, encoding: String = "", offset: Int? = nil, line: Int = 0, needle: String? = nil
  ) {
    guard !d.saving else { return }
    d.loading = true
    d.pad.isEditable = false
    d.request += 1
    update()
    let token = d.request
    let p = d.path
    let rev = d.revision
    var params: Dict = ["encoding": encoding]
    if let offset { params["offset"] = max(0, offset) }
    let args = params
    worker.addOperation {
      let r = core("open", p, args)
      DispatchQueue.main.async {
        guard self.docs.contains(d), d.request == token, d.revision == rev else { return }
        d.loading = false
        if let e = r["error"] as? String {
          d.pad.isEditable = !d.viewer && (d.dirty || !d.stamp.isEmpty)
          if e == "Unknown encoding" && encoding.isEmpty {
            let sample =
              (try? FileHandle(forReadingFrom: URL(fileURLWithPath: p)).read(upToCount: 256))
              ?? Data()
            let previews = [String.Encoding.windowsCP1254, .windowsCP1252].map {
              String(data: sample, encoding: $0) ?? "Unavailable"
            }
            let i = choice(
              "Choose encoding", "Windows-1254\n\(previews[0])\n\nWindows-1252\n\(previews[1])",
              ["Windows-1254", "Windows-1252", "Cancel"])
            if i < 2 {
              self.load(d, encoding: codecs[4 + i])
              return
            }
          } else {
            warn(e)
          }
          if d.stamp.isEmpty && !d.dirty { self.close(d, remember: false) }
          return
        }
        d.stamp = r["stamp"] as! String
        d.identity = r["identity"] as! String
        d.encoding = r["encoding"] as! String
        d.locked = r["protected"] as! Bool
        d.viewer = r["offset"] != nil
        d.size = r["size"] as! Int
        d.offset = r["offset"] as? Int ?? 0
        d.next = r["next"] as? Int ?? 0
        d.setText(r["text"] as! String)
        d.pad.isEditable = !d.viewer
        d.dirty = false
        d.changed = false
        d.revision += 1
        d.marks = []
        if self.active === d {
          self.style()
          d.resize()
        }
        d.goto(NSRange(location: min(d.cursor, d.ns.length), length: 0))
        if d.scrollY > 0 { d.scroll.contentView.scroll(to: NSPoint(x: 0, y: d.scrollY)) }
        d.cursor = 0
        d.scrollY = 0
        if line > 0 { self.go(d, line) }
        if let needle {
          let match = d.ns.range(of: needle, options: .literal)
          if match.location != NSNotFound { d.goto(match) }
        }
        if self.active === d {
          self.update()
          self.highlight()
          if !self.bar.isHidden { self.bar.reset() }
        }
      }
    }
  }
  func save(_ d: Document, asCopy: Bool = false, after: (() -> Void)? = nil) {
    guard !d.saving, !d.loading, !d.viewer else { return }
    var p = d.path
    var expected = d.stamp
    if p.isEmpty || asCopy || d.locked || d.changed {
      let panel = NSSavePanel()
      panel.nameFieldStringValue = d.title
      panel.title = d.changed || d.locked ? "Save a Copy" : "Save As"
      guard panel.runModal() == .OK, let path = panel.url?.path else { return }
      p = path
      let info = core("stat", p)
      if p == d.path || (info["identity"] as? String) == d.identity {
        if d.changed || d.locked {
          warn("Choose a different destination.")
          return
        }
      } else {
        if self.docs.contains(where: {
          $0 !== d && ($0.path == p || $0.identity == info["identity"] as? String)
        }) {
          warn("Already open in another tab.")
          return
        }
        expected = info["stamp"] as? String ?? ""
      }
    }
    let target = p
    let rev = d.revision
    let params: Dict = ["stamp": expected, "encoding": d.encoding, "text": d.pad.string]
    d.saving = true
    worker.addOperation {
      let r = core("save", target, params)
      DispatchQueue.main.async {
        d.saving = false
        if let error = r["error"] as? String {
          if choice("Save failed", error, ["Cancel", "Save As…"]) == 1 {
            self.save(d, asCopy: true, after: after)
          }
          return
        }
        d.path = target
        d.title = (target as NSString).lastPathComponent
        d.stamp = r["stamp"] as! String
        d.identity = r["identity"] as! String
        d.locked = false
        d.changed = false
        d.dirty = d.revision != rev
        if d.language == languages[0],
          let i = extensions.firstIndex(of: (target as NSString).pathExtension)
        {
          d.language = languages[i]
        }
        self.tabs()
        self.update()
        self.highlight()
        self.checkpoint()
        if !d.dirty { after?() }
      }
    }
  }
  func watch() {
    guard let d = active, !d.path.isEmpty, !d.loading, !d.saving, !d.changed else { return }
    if core("stat", d.path)["stamp"] as? String != d.stamp {
      d.changed = true
      update()
      if d.viewer {
        d.setText("")
        load(d, offset: d.offset)
      }
    }
  }
  func close(_ d: Document, remember: Bool = true) {
    guard !d.saving, let i = docs.firstIndex(of: d) else { return }
    if d.dirty {
      switch choice(
        "Save changes to \(d.title)?", "Discarding removes the recovery draft.",
        ["Save", "Cancel", "Discard"])
      {
      case 0:
        save(d) { self.close(d) }
        return
      case 2: break
      default: return
      }
    }
    if remember && !d.path.isEmpty { closed.append(d.path) }
    docs.remove(at: i)
    if docs.isEmpty {
      newTab()
    } else if d === active {
      activate(docs[min(i, docs.count - 1)])
    } else {
      tabs()
    }
    if checkpoint() || d.dirty { removeDraft(d.id) }
  }
  func removeDraft(_ id: String) {
    for ext in ["json", "bak"] {
      let u = history.appendingPathComponent(id + "." + ext)
      if fm.fileExists(atPath: u.path) {
        do { try fm.removeItem(at: u) } catch { warn(error.localizedDescription) }
      }
    }
  }
  func prefs() {
    do {
      try atomic(["mode": mode, "toolbar": toolbar, "zoom": zoom, "recovery": recovery], settings)
    } catch { warn(error.localizedDescription) }
  }
  func restore() {
    do {
      try fm.createDirectory(
        at: profile, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
      try fm.createDirectory(
        at: history, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
    } catch {
      restoreError = true
      warn("Recovery unavailable. " + error.localizedDescription)
    }
    if let v = readJSON(settings) {
      mode = v["mode"] as? String ?? mode
      toolbar = v["toolbar"] as? Bool ?? true
      zoom = v["zoom"] as? CGFloat ?? 13
      recovery = v["recovery"] as? Bool ?? true
    }
    appearance()
    guard recovery else { return }
    var v = readJSON(session)
    if v == nil && fm.fileExists(atPath: session.path) {
      if env["RSPAD_TEST"] == "damaged" {
        print("damaged manifest detected")
      } else {
        warn("Session metadata damaged. Recovering available drafts.")
      }
      let ids = Set(
        ((try? fm.contentsOfDirectory(at: history, includingPropertiesForKeys: nil)) ?? []).map {
          $0.deletingPathExtension().lastPathComponent
        })
      v = ["tabs": ids.map { ["id": $0, "dirty": true] }]
    }
    guard let v, let tabs = v["tabs"] as? [Dict] else { return }
    for row in tabs {
      guard let id = row["id"] as? String, UUID(uuidString: id) != nil else { continue }
      let d = Document(row["title"] as? String ?? "Recovered", id: id)
      d.path = row["path"] as? String ?? ""
      d.language = row["lang"] as? String ?? languages[0]
      d.cursor = max(0, row["cursor"] as? Int ?? 0)
      d.scrollY = row["scroll"] as? CGFloat ?? 0
      if row["dirty"] as? Bool == true {
        guard
          let draft = readJSON(history.appendingPathComponent(id + ".json"))
            ?? readJSON(history.appendingPathComponent(id + ".bak")),
          let text = draft["text"] as? String
        else {
          warn("A recovery record is unreadable. The original record has been retained.")
          continue
        }
        d.setText(text)
        d.dirty = true
        d.checkpoint = 0
        d.encoding = draft["encoding"] as? String ?? "UTF-8"
        d.stamp = draft["stamp"] as? String ?? ""
        d.path = draft["path"] as? String ?? d.path
        if !d.path.isEmpty {
          let stat = core("stat", d.path)
          d.changed = stat["stamp"] as? String != d.stamp
          d.identity = stat["identity"] as? String ?? ""
        }
        d.goto(NSRange(location: min(d.cursor, d.ns.length), length: 0))
      } else if !d.path.isEmpty {
        d.lazy = true
        d.pad.isEditable = false
      }
      docs.append(d)
      number += 1
    }
    if pending.isEmpty, let d = docs.first(where: { $0.id == v["active"] as? String }) ?? docs.first
    {
      activate(d)
    }
  }
  @discardableResult func checkpoint(_ force: Bool = false) -> Bool {
    guard recovery, !restoreError else {
      if force && restoreError && docs.contains(where: { $0.dirty }) {
        warn("Recovery unavailable. Save drafts before quitting.")
      }
      return !recovery || !docs.contains(where: { $0.dirty })
    }
    do {
      var tabs = [Dict]()
      for d in docs {
        if d.dirty && d.revision != d.checkpoint {
          let u = history.appendingPathComponent(d.id + ".json")
          let backup = history.appendingPathComponent(d.id + ".bak")
          let tmp = history.appendingPathComponent(d.id + ".tmp")
          try atomic(
            ["text": d.pad.string, "path": d.path, "stamp": d.stamp, "encoding": d.encoding], tmp)
          guard let check = readJSON(tmp)?["text"] as? String,
            check.utf8.elementsEqual(d.pad.string.utf8)
          else { throw CocoaError(.fileWriteUnknown) }
          if readJSON(u) != nil { try Data(contentsOf: u).write(to: backup, options: .atomic) }
          if rename(tmp.path, u.path) != 0 { throw CocoaError(.fileWriteUnknown) }
          d.checkpoint = d.revision
        }
        tabs.append([
          "id": d.id, "title": d.title, "path": d.path, "lang": d.language, "dirty": d.dirty,
          "cursor": d.lazy || d.loading ? d.cursor : d.pad.selectedRange().location,
          "scroll": d.lazy || d.loading ? d.scrollY : d.scroll.contentView.bounds.minY,
        ])
      }
      try atomic(["tabs": tabs, "active": active?.id ?? ""], session)
      for d in docs where !d.dirty && d.checkpoint >= 0 {
        removeDraft(d.id)
        d.checkpoint = -1
      }
      return true
    } catch {
      if force {
        warn("Recovery failed. Save your changes before quitting. " + error.localizedDescription)
      } else {
        window.title = "Recovery failed — Save your changes"
      }
      return false
    }
  }
  func clearHistory() {
    guard
      choice(
        "Clear recovery history?",
        "Saved files and open tabs stay intact. Current drafts will be checkpointed again if recovery is on.",
        ["Cancel", "Clear"]) == 1
    else { return }
    do {
      if fm.fileExists(atPath: session.path) { try fm.removeItem(at: session) }
      for u in try fm.contentsOfDirectory(at: history, includingPropertiesForKeys: nil)
      where UUID(uuidString: u.deletingPathExtension().lastPathComponent) != nil {
        try fm.removeItem(at: u)
      }
      for d in docs { d.checkpoint = -1 }
      checkpoint()
    } catch { warn(error.localizedDescription) }
  }
}
