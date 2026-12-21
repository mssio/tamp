// Render the Finder background at both point densities with the system font.
import AppKit

let width = 660, height = 410
func color(_ rgb: Int, _ opacity: CGFloat = 1) -> NSColor {
    NSColor(srgbRed: CGFloat(rgb >> 16) / 255, green: CGFloat((rgb >> 8) & 255) / 255,
            blue: CGFloat(rgb & 255) / 255, alpha: opacity)
}

func draw() {
    let canvas = NSRect(x: 0, y: 0, width: width, height: height)
    NSGradient(starting: color(0xF9FBFF), ending: color(0xD6E7FF))!.draw(in: canvas, angle: -72)
    // Two banks of contour lines narrow toward the middle, like compressed frames.
    for n in 0..<38 {
        let y = CGFloat(n) * 4
        let curve = NSBezierPath()
        curve.move(to: NSPoint(x: -10, y: 115 - y))
        curve.curve(to: NSPoint(x: 670, y: 42 - y * 0.57),
                    controlPoint1: NSPoint(x: 175, y: -98 + y * 0.25),
                    controlPoint2: NSPoint(x: 455, y: 175 - y))
        curve.lineWidth = 1.2
        color(0x3577DF, 0.28).setStroke()
        curve.stroke()
    }
    for i in 0..<31 {
        let offset = CGFloat(i) * 5
        let path = NSBezierPath()
        path.move(to: NSPoint(x: 418 + offset, y: 425))
        path.curve(to: NSPoint(x: 684, y: 286 - offset),
                   controlPoint1: NSPoint(x: 560 + offset, y: 385),
                   controlPoint2: NSPoint(x: 590, y: 296 - offset))
        color(0x6185EC, 0.16).setStroke()
        path.stroke()
    }
    func label(_ text: String, y: CGFloat, size: CGFloat, weight: NSFont.Weight, ink: Int) {
        let string = NSAttributedString(string: text, attributes: [
            .font: NSFont.systemFont(ofSize: size, weight: weight), .foregroundColor: color(ink)])
        string.draw(at: NSPoint(x: (CGFloat(width) - string.size().width)/2, y: y))
    }
    label("Install Tamp", y: 321, size: 34, weight: .bold, ink: 0x122946)
    label("Drag Tamp to Applications.", y: 291, size: 17, weight: .medium, ink: 0x465D7C)
    // Finder places the real app and alias at y=205 from the top.
    for x in [166,494] {
        let well = NSBezierPath(roundedRect: NSRect(x:x-73,y:105,width:146,height:163),
                                xRadius:28,yRadius:28)
        color(0xFFFFFF,0.52).setFill()
        well.fill()
        color(0xFFFFFF,0.95).setStroke()
        well.stroke()
    }
    let arrow = NSBezierPath()
    arrow.lineWidth=4
    arrow.lineCapStyle = .round
    arrow.lineJoinStyle = .round
    arrow.move(to:NSPoint(x:288,y:205))
    arrow.line(to:NSPoint(x:372,y:205))
    arrow.move(to:NSPoint(x:359,y:218))
    arrow.line(to:NSPoint(x:372,y:205))
    arrow.line(to:NSPoint(x:359,y:192))
    color(0x216CE2).setStroke()
    arrow.stroke()
}

for scale in [1,2] {
    let bitmap=NSBitmapImageRep(bitmapDataPlanes:nil,pixelsWide:width*scale,pixelsHigh:height*scale,
        bitsPerSample:8,samplesPerPixel:4,hasAlpha:true,isPlanar:false,colorSpaceName:.deviceRGB,
        bytesPerRow:0,bitsPerPixel:0)!
    bitmap.size = NSSize(width:width,height:height)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current=NSGraphicsContext(bitmapImageRep:bitmap)
    draw()
    NSGraphicsContext.restoreGraphicsState()
    let filename = scale == 1 ? "install.png" : "install@2x.png"
    let output=URL(fileURLWithPath:CommandLine.arguments[1]).appendingPathComponent(filename)
    try bitmap.representation(using:.png,properties:[:])!.write(to:output)
}
