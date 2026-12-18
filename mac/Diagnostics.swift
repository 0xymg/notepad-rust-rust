import AppKit

func capture(_ file: String) {
  let view = app.root
  app.window.displayIfNeeded()
  guard let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds) else {
    fatalError("Bitmap unavailable")
  }
  view.cacheDisplay(in: view.bounds, to: rep)
  try! rep.representation(using: .png, properties: [:])!.write(
    to: profile.appendingPathComponent(file + ".png"))
}
func runTests() {
  guard let test = env["RSPAD_TEST"], env["RSPAD_PROFILE"] != nil,
    profile.lastPathComponent.hasPrefix("test-")
  else { return }
  let d = app.active!
  if test == "idle" {
    DispatchQueue.main.asyncAfter(deadline: .now() + 30) {
      let start = clock()
      let time = ProcessInfo.processInfo.systemUptime
      DispatchQueue.main.asyncAfter(deadline: .now() + 60) {
        let elapsed = ProcessInfo.processInfo.systemUptime - time
        let cpu = Double(clock() - start) * 100 / Double(CLOCKS_PER_SEC) / elapsed
        var info = task_vm_info_data_t()
        var count = mach_msg_type_number_t(
          MemoryLayout.size(ofValue: info) / MemoryLayout<integer_t>.size)
        let status = withUnsafeMutablePointer(to: &info) { ptr in
          ptr.withMemoryRebound(to: integer_t.self, capacity: Int(count)) {
            task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count)
          }
        }
        print(
          "seconds", elapsed, "cpu_percent", cpu, "status", status, "physical_bytes",
          info.phys_footprint)
        exit(0)
      }
    }
    return
  }
  if test == "saving" {
    let p = profile.appendingPathComponent("test.txt")
    d.path = p.path
    d.pad.insertText("version 1", replacementRange: d.pad.selectedRange())
    app.save(d)
    d.pad.insertText(" more", replacementRange: d.pad.selectedRange())
    func verify() {
      if d.saving {
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.03) { verify() }
        return
      }
      let saved = try! String(contentsOf: p, encoding: .utf8)
      precondition(saved == "version 1" && d.pad.string == "version 1 more" && d.dirty)
      precondition(app.checkpoint(true))
      try! fm.removeItem(at: p)
      app.watch()
      precondition(d.changed && d.dirty && d.ns.length == 14)
      print("save preserved newer edit and detected missing source")
      exit(0)
    }
    verify()
    return
  }
  if test == "columns" {
    d.setText("abc\ndef\nghi")
    d.pad.setColumns([1, 5, 9].map { NSValue(range: NSRange(location: $0, length: 0)) })
    trace("count \(d.pad.columns.count)")
    d.pad.insertText("Ş", replacementRange: NSRange(location: NSNotFound, length: 0))
    trace("length \(d.ns.length)")
    precondition(d.pad.string == "aŞbc\ndŞef\ngŞhi")
    d.pad.deleteBackward(nil)
    precondition(d.pad.string == "abc\ndef\nghi")
    print("three insertions and deletions")
    exit(0)
  }
  if test == "restore" || test == "damaged" {
    precondition(d.pad.string == "Şığ😀e\u{301}\r\nfn main() {}\n" && d.dirty)
    print("verified recovery")
    exit(0)
  }
  if test == "session" {
    precondition(
      app.docs.count == 30 && app.docs.filter { $0.dirty }.count == 3
        && app.docs.filter { $0.lazy }.count == 27)
    print("session restored")
    exit(0)
  }
  if test == "fixture" {
    func wait() {
      if d.loading {
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.01) { wait() }
        return
      }
      precondition(d.ns.length > 0)
      measure("loaded")
      print("viewer", d.viewer, "length", d.ns.length)
      exit(0)
    }
    wait()
    return
  }
  precondition(app.window.firstResponder === d.pad && d.ns.length == 0)
  d.pad.insertText("Ş", replacementRange: d.pad.selectedRange())
  measure("insert")
  app.window.displayIfNeeded()
  measure("drawProxy")
  DispatchQueue.main.asyncAfter(deadline: .now() + 0.12) {
    precondition(d.pad.string == "Ş" && d.dirty)
    if test == "launch" {
      print("retained")
      exit(0)
    }
    d.pad.insertText("ığ😀e\u{301}\r\nfn main() {}\n", replacementRange: d.pad.selectedRange())
    precondition(d.starts == [0, 9, 22], "bad offsets \(d.starts)")
    precondition(app.checkpoint(true))
    if test == "crash" {
      print("checkpoint")
      fflush(stdout)
      kill(getpid(), SIGKILL)
      return
    }
    app.newTab()
    let other = app.active!
    other.pad.insertText("beta\nalpha\nbeta\n", replacementRange: other.pad.selectedRange())
    other.pad.breakUndoCoalescing()
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.08) {
      app.transform("Sort Lines")
      precondition(other.pad.string == "alpha\nbeta\nbeta\n", "sort")
      DispatchQueue.main.asyncAfter(deadline: .now() + 0.08) {
        app.undoAction(false)
        trace("undo length \(other.ns.length), can redo \(other.undo.canRedo)")
        precondition(other.pad.string == "beta\nalpha\nbeta\n", "undo")
        app.undoAction(true)
        precondition(other.pad.string == "alpha\nbeta\nbeta\n", "redo")
        other.pad.setSelectedRange(NSRange(location: 0, length: 0))
        app.bar.show(true)
        app.bar.field.stringValue = "beta"
        app.bar.replacement.stringValue = "omega"
        app.bar.reset()
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) {
          precondition(app.bar.ranges.count == 2)
          app.bar.replace(true)
          precondition(other.pad.string == "alpha\nomega\nomega\n")
          app.bar.hide()
          precondition(app.window.firstResponder === other.pad)
          for _ in 0..<20 {
            let time = DispatchTime.now().uptimeNanoseconds
            app.newTab()
            precondition(app.window.firstResponder === app.active!.pad)
            print("newtab", DispatchTime.now().uptimeNanoseconds - time)
            app.close(app.active!)
          }
          app.activate(other)
          for i in 0..<40 {
            let start = DispatchTime.now().uptimeNanoseconds
            let target = i % 2 == 0 ? d : other
            app.activate(target)
            precondition(app.window.firstResponder === target.pad)
            print("switch", DispatchTime.now().uptimeNanoseconds - start)
          }
          app.activate(d)
          d.language = "Rust"
          app.mode = "Light"
          app.appearance()
          app.style()
          DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) {
            capture("light")
            app.window.setContentSize(NSSize(width: 490, height: 420))
            app.mode = "Dark"
            app.appearance()
            app.style()
            app.bar.show(true)
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) {
              capture("dark")
              precondition(app.checkpoint(true))
              print("smoke passed")
              exit(0)
            }
          }
        }
      }
    }

  }
}
