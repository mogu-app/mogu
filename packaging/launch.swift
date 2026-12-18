// Exercise the installed app with no preview flags on a fresh hosted runner.
// Only the child created here is inspected and asked to quit.
import AppKit
import CoreGraphics

func fail(_ reason: String) -> Never {
    FileHandle.standardError.write(Data((reason + "\n").utf8))
    exit(1)
}

let env = ProcessInfo.processInfo.environment
guard env["GITHUB_ACTIONS"] == "true", env["RUNNER_ENVIRONMENT"] == "github-hosted",
      CommandLine.arguments.count == 2 else {
    fail("Ordinary startup verification requires a clean hosted runner")
}
let executable = URL(fileURLWithPath: CommandLine.arguments[1]).resolvingSymlinksInPath()

func hasWindow(_ pid: pid_t) -> Bool {
    guard let windows = CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID)
        as? [[String: Any]] else { return false }
    return windows.contains { row in
        guard row[kCGWindowOwnerPID as String] as? pid_t == pid,
              row[kCGWindowLayer as String] as? Int == 0,
              let bounds = row[kCGWindowBounds as String] as? [String: Any],
              let frame = CGRect(dictionaryRepresentation: bounds as CFDictionary)
        else { return false }
        return frame.width >= 640 && frame.height >= 440
    }
}

for attempt in 1...2 {
    let app = Process()
    app.executableURL = executable
    try app.run()
    let pid = app.processIdentifier
    let deadline = Date().addingTimeInterval(25)
    while app.isRunning && Date() < deadline && !hasWindow(pid) {
        RunLoop.current.run(until: Date().addingTimeInterval(0.1))
    }
    RunLoop.current.run(until: Date().addingTimeInterval(1))
    guard app.isRunning, hasWindow(pid),
          let running = NSRunningApplication(processIdentifier: pid),
          running.executableURL?.resolvingSymlinksInPath().path == executable.path,
          running.bundleIdentifier == "io.github.mogu-app.mogu",
          running.terminate() else {
        fail("Installed Mogu did not open its window or accept quit")
    }
    let closing = Date().addingTimeInterval(15)
    while app.isRunning && Date() < closing {
        RunLoop.current.run(until: Date().addingTimeInterval(0.1))
    }
    guard !app.isRunning, app.terminationReason == .exit, app.terminationStatus == 0 else {
        fail("Installed Mogu did not exit normally")
    }
    print("Mogu normal launch \(attempt) showed a window and quit")
}
