// Capture one app's window, never the rest of the screen:
//   swift window-shot.swift <pid> <out.png>
// Finds the largest on-screen window owned by <pid> and runs
// `screencapture -l <window id> -o` on it (no shadow).
import CoreGraphics
import Foundation

let args = CommandLine.arguments
guard args.count == 3, let pid = Int32(args[1]) else {
  FileHandle.standardError.write("usage: window-shot.swift <pid> <out.png>\n".data(using: .utf8)!)
  exit(2)
}
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
let mine = list.filter { ($0[kCGWindowOwnerPID as String] as? Int32) == pid && ($0[kCGWindowLayer as String] as? Int) == 0 }
func area(_ w: [String: Any]) -> Double {
  let b = w[kCGWindowBounds as String] as? [String: Double] ?? [:]
  return (b["Width"] ?? 0) * (b["Height"] ?? 0)
}
guard let window = mine.max(by: { area($0) < area($1) }), let id = window[kCGWindowNumber as String] as? Int else {
  FileHandle.standardError.write("no on-screen window for pid \(pid)\n".data(using: .utf8)!)
  exit(1)
}
let task = Process()
task.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
task.arguments = ["-x", "-o", "-l", String(id), args[2]]
try task.run()
task.waitUntilExit()
exit(task.terminationStatus)
