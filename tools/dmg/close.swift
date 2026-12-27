// Click the launcher's own Close button the way a mouse does. It is at the top right of its window.
import CoreGraphics
import Foundation

let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
let ours = all.filter { ($0["kCGWindowOwnerName"] as? String ?? "").lowercased().contains("kestrel") }
let areas = ours.compactMap { CGRect(dictionaryRepresentation: $0["kCGWindowBounds"] as! CFDictionary) }
guard let window = areas.first(where: { $0.width > 400 && $0.height > 300 }) else {
    print("The launcher has no window.")
    exit(1)
}
func send(_ kind: CGEventType, _ left: CGFloat = 0) {
    let at = CGPoint(x: window.maxX - 20 - left, y: window.minY + 23)
    CGEvent(mouseEventSource: nil, mouseType: kind, mouseCursorPosition: at, mouseButton: .left)!
        .post(tap: .cghidEventTap)
    usleep(100_000)
}
send(.mouseMoved, 10)
send(.mouseMoved)
send(.leftMouseDown)
send(.leftMouseUp)
