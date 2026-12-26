// Does this process have a normal window on the screen? For packaging/macos/check-app.sh:
//
//   has-window <pid>    (ends with 0 if it has one, 1 if not)
//
// Only each window's owner and layer are read, never its title, so this needs no Screen
// Recording permission.
import CoreGraphics
import Foundation

guard CommandLine.arguments.count == 2, let pid = Int(CommandLine.arguments[1]) else {
    print("usage: has-window <pid>")
    exit(2)
}
let windows = CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID) as? [[String: Any]] ?? []
let found = windows.contains { window in
    (window[kCGWindowOwnerPID as String] as? Int) == pid
        && (window[kCGWindowLayer as String] as? Int) == 0
}
exit(found ? 0 : 1)
