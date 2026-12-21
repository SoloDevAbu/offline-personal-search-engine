import AppKit

let process = Process()
process.executableURL = URL(fileURLWithPath: CommandLine.arguments[1])
try process.run()
let pid = process.processIdentifier
var visible = false
for _ in 0..<60 {
    let windows = CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID) as? [[String: Any]]
    if windows?.contains(where: {
        ($0[kCGWindowOwnerPID as String] as? Int32) == pid &&
        ($0[kCGWindowLayer as String] as? Int) == 0
    }) == true {
        visible = true
        break
    }
    Thread.sleep(forTimeInterval: 0.5)
}
if visible { Thread.sleep(forTimeInterval: 2) }
guard visible, NSRunningApplication(processIdentifier: pid)?.terminate() == true else {
    if process.isRunning { process.terminate() }
    fatalError("Installed application failed window or shutdown check")
}
process.waitUntilExit()
guard process.terminationStatus == 0 else { fatalError("Unclean exit") }
