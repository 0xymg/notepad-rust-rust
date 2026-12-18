import AppKit

let entry = DispatchTime.now().uptimeNanoseconds
func measure(_ event: String) {
  if env["RSPAD_BENCH"] != nil { print(event, DispatchTime.now().uptimeNanoseconds - entry) }
}
func trace(_ s: String) { if env["RSPAD_TEST"] != nil { fputs(s + "\n", stderr) } }
if env["RSPAD_BENCH"] != nil { print("entry_ns", entry) }
let application = NSApplication.shared
trace("app")
let app = Controller()
application.setActivationPolicy(.regular)
application.delegate = app
trace("run")
if env["RSPAD_TEST"] != nil {
  application.finishLaunching()
  if !app.ready {
    app.applicationDidFinishLaunching(
      Notification(name: NSApplication.didFinishLaunchingNotification))
  }
  RunLoop.main.run()
} else {
  application.run()
}
