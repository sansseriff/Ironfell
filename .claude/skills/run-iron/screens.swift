// The displays, for frame-modes.ts: name, global top-left (points, as Chrome's
// window bounds take them), size, refresh rate and scale, one per line.
import AppKit
let main = NSScreen.screens[0].frame
for s in NSScreen.screens {
  let f = s.frame
  print("\(Int(f.origin.x))\t\(Int(main.height - f.origin.y - f.height))\t\(Int(f.width))\t\(Int(f.height))\t\(s.maximumFramesPerSecond)\t\(s.backingScaleFactor)\t\(s.localizedName)")
}
