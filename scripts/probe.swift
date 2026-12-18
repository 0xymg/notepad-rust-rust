import AppKit

let start = DispatchTime.now().uptimeNanoseconds
func stamp(_ s: String) { print(s, DispatchTime.now().uptimeNanoseconds - start) }
let app = NSApplication.shared
app.setActivationPolicy(.regular)
let w = NSWindow(
  contentRect: NSMakeRect(0, 0, 860, 580), styleMask: [.titled, .resizable, .closable],
  backing: .buffered, defer: false)
w.center()
let mode = CommandLine.arguments.last!
let editor = mode == "shell" ? nil : NSTextView(frame: w.contentView!.bounds)
if let editor { w.contentView = editor }
app.finishLaunching()
w.makeKeyAndOrderFront(nil)
stamp("window")
if let t = editor {
  precondition(w.makeFirstResponder(t))
  stamp("focus")
  t.insertText("Ş", replacementRange: NSRange(location: 0, length: 0))
  stamp("input")
  if mode == "syntax" {
    _ = try! NSRegularExpression(pattern: "true|false|null|fn|let|pub")
    stamp("patterns")
  }
  w.displayIfNeeded()
  stamp("drawProxy")
  RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.1))
  precondition(t.string == "Ş")
  t.insertText("ığ 🥳 e\u{301}", replacementRange: t.selectedRange())
  precondition(t.string == "Şığ 🥳 e\u{301}")
}
