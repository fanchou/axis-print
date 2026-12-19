import Cocoa
import FlutterMacOS

@main
class AppDelegate: FlutterAppDelegate {
  override func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
    return true
  }

  override func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool {
    return true
  }

  override func application(_ application: NSApplication, open urls: [URL]) {
    if let first = urls.first, let window = mainFlutterWindow as? MainFlutterWindow {
      window.notifyDroppedFile(first.path)
    }
    super.application(application, open: urls)
  }
}
