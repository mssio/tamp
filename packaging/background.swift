// Render the Finder background at both point densities with the system font.
import AppKit

let width = 660, height = 410
func color(_ rgb: Int, _ opacity: CGFloat = 1) -> NSColor {
    NSColor(srgbRed: CGFloat(rgb >> 16) / 255, green: CGFloat((rgb >> 8) & 255) / 255,
            blue: CGFloat(rgb & 255) / 255, alpha: opacity)
}

func draw() {
    let canvas = NSRect(x: 0, y: 0, width: width, height: height)
    NSGradient(colors: [color(0x417CE8), color(0x2457CA), color(0x122F8B)])!
        .draw(in: canvas, angle: -58)

    // Echo the icon's two glass plates around a play-shaped opening.
    // Finder draws the actual icons and their names on the upper plate.
    func plate(upper: Bool) {
        let shape = NSBezierPath()
        shape.move(to: NSPoint(x: -4, y: 0))
        shape.line(to: NSPoint(x: 311, y: 0))
        shape.curve(to: NSPoint(x: 315, y: 4), controlPoint1: NSPoint(x: 314, y: 0),
                    controlPoint2: NSPoint(x: 315, y: 1))
        shape.line(to: NSPoint(x: 315, y: 17))
        shape.curve(to: NSPoint(x: 322, y: 21), controlPoint1: NSPoint(x: 315, y: 22),
                    controlPoint2: NSPoint(x: 318, y: 23))
        shape.line(to: NSPoint(x: 358, y: 1))
        shape.line(to: NSPoint(x: 363, y: 0))
        shape.line(to: NSPoint(x: 664, y: 0))
        shape.line(to: NSPoint(x: 664, y: 360))
        shape.line(to: NSPoint(x: -4, y: 360))
        shape.close()
        shape.transform(using: AffineTransform(m11: 1, m12: 0, m21: 0, m22: upper ? 1 : -1,
                                               tX: 0, tY: upper ? 80 : 72))
        NSGraphicsContext.saveGraphicsState()
        let shadow = NSShadow()
        shadow.shadowOffset = NSSize(width: 0, height: -6)
        shadow.shadowBlurRadius = 14
        shadow.shadowColor = color(0x051C72, 0.55)
        shadow.set()
        color(0x8BD6FD).setFill()
        shape.fill()
        NSGraphicsContext.restoreGraphicsState()
        let tones = upper ? [0x84C9FA, 0xD6F2FF, 0xF2FAFF, 0xB8E6FF] : [0x508BDF, 0x81C8F5, 0xB9EFFF]
        NSGradient(colors: tones.map { color($0) })!.draw(in: shape, angle: upper ? 72 : 20)
        shape.lineWidth = 4
        color(0x4488E0, 0.36).setStroke()
        shape.stroke()
        shape.lineWidth = 1.5
        color(0xECFFFF, 0.95).setStroke()
        shape.stroke()
    }
    plate(upper: false)
    plate(upper: true)
    func label(_ text: String, y: CGFloat, size: CGFloat, weight: NSFont.Weight, ink: Int) {
        let string = NSAttributedString(string: text, attributes: [
            .font: NSFont.systemFont(ofSize: size, weight: weight), .foregroundColor: color(ink)])
        string.draw(at: NSPoint(x: (CGFloat(width) - string.size().width)/2, y: y))
    }
    label("Install Tamp", y: 321, size: 34, weight: .bold, ink: 0x103483)
    label("Drag Tamp to Applications.", y: 291, size: 17, weight: .medium, ink: 0x30548B)
    // Finder places the real app and alias at y=205 from the top.
    for x in [166,494] {
        let well = NSBezierPath(roundedRect: NSRect(x:x-73,y:105,width:146,height:163),
                                xRadius:28,yRadius:28)
        color(0xFFFFFF,0.46).setFill()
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
    color(0x2055CB).setStroke()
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
