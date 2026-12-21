// Menu bar icon (docs/spec/macos-shell.md §1): ㄅ on a key cap, monochrome template, the same
// shape as packaging/AppIcon.icon. Drawn here; no font is used.
//
//   swift scripts/make-icon.swift <out.tiff>
//
// The TIFF holds a 16 px and a 32 px (Retina) representation of the same 16 pt image.
import AppKit

guard CommandLine.arguments.count == 2 else {
    FileHandle.standardError.write(Data("usage: make-icon.swift <out.tiff>\n".utf8))
    exit(64)
}

func draw(pixels: Int) -> NSBitmapImageRep {
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
        bytesPerRow: 0, bitsPerPixel: 0)!
    rep.size = NSSize(width: 16, height: 16)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    // No scaleBy here: with rep.size at 16 pt, the context already maps points to pixels. An
    // extra scale drew only the lower-left quarter into the 32 px (Retina) representation, which
    // is what the menu bar showed.

    // The key cap: a rounded square outline, inset so the stroke stays inside the 16 pt box.
    NSColor.black.setStroke()
    let box = NSBezierPath(roundedRect: NSRect(x: 1, y: 1, width: 14, height: 14), xRadius: 3.4, yRadius: 3.4)
    box.lineWidth = 1.2
    box.stroke()

    // ㄅ: the short falling stroke, then across, down and the hook.
    let glyph = NSBezierPath()
    glyph.move(to: NSPoint(x: 7.2, y: 12.4))
    glyph.curve(to: NSPoint(x: 4.7, y: 8.9), controlPoint1: NSPoint(x: 6.6, y: 11), controlPoint2: NSPoint(x: 5.8, y: 9.9))
    glyph.line(to: NSPoint(x: 11.4, y: 8.9))
    glyph.curve(to: NSPoint(x: 8.3, y: 3.7), controlPoint1: NSPoint(x: 11.4, y: 5.9), controlPoint2: NSPoint(x: 10.9, y: 3.9))
    glyph.lineWidth = 1.5
    glyph.lineCapStyle = .round
    glyph.lineJoinStyle = .round
    glyph.stroke()

    NSGraphicsContext.restoreGraphicsState()
    return rep
}

let data = NSBitmapImageRep.tiffRepresentationOfImageReps(in: [draw(pixels: 16), draw(pixels: 32)], using: .lzw, factor: 0)!
try data.write(to: URL(fileURLWithPath: CommandLine.arguments[1]))
