import AppKit

let colors: [(CGFloat, CGFloat, CGFloat)] = [
    (255, 255, 255), (255, 255, 0), (0, 255, 255), (0, 255, 0),
    (255, 0, 255), (255, 0, 0), (0, 0, 255), (128, 128, 128),
]

final class Bars: NSView {
    override func draw(_ dirtyRect: NSRect) {
        let width = bounds.width / CGFloat(colors.count)
        for (index, color) in colors.enumerated() {
            NSColor(srgbRed: color.0 / 255, green: color.1 / 255, blue: color.2 / 255, alpha: 1).setFill()
            NSRect(x: CGFloat(index) * width, y: 0, width: width, height: bounds.height).fill()
        }
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.regular)
var window: NSWindow! = NSWindow(contentRect: NSRect(x: 100, y: 100, width: 640, height: 360),
                      styleMask: [.titled, .closable, .resizable], backing: .buffered, defer: false)
window.isReleasedWhenClosed = false
window.title = CommandLine.arguments[1]
window.contentView = Bars()
window.makeKeyAndOrderFront(nil)
app.activate(ignoringOtherApps: true)
Thread.detachNewThread {
    while let line = readLine() {
        let parts = line.split(separator: " ")
        DispatchQueue.main.sync {
            if parts.first == "resize", let width = Double(parts[1]), let height = Double(parts[2]) {
                window.setContentSize(NSSize(width: width, height: height))
            } else if parts.first == "close" {
                window.close()
                window = nil
            } else if parts.first == "hide" {
                app.hide(nil)
            } else if parts.first == "fullscreen" {
                window.toggleFullScreen(nil)
            }
        }
    }
    exit(0)
}
app.run()
