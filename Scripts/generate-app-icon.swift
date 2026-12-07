#!/usr/bin/env swift

import AppKit

let assets = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
    .appendingPathComponent("LidRelay/Resources/Assets.xcassets", isDirectory: true)
let appIcons = assets.appendingPathComponent("AppIcon.appiconset", isDirectory: true)
let appGlyphs = assets.appendingPathComponent("AppGlyph.imageset", isDirectory: true)
let canvasSize = 1024

guard let colorSpace = CGColorSpace(name: CGColorSpace.sRGB) else {
    fatalError("Could not open the sRGB color space")
}

func color(_ hex: UInt32, alpha: CGFloat = 1) -> CGColor {
    CGColor(
        srgbRed: CGFloat((hex >> 16) & 0xff) / 255,
        green: CGFloat((hex >> 8) & 0xff) / 255,
        blue: CGFloat(hex & 0xff) / 255,
        alpha: alpha
    )
}

func bitmap(size: Int) -> CGContext {
    guard let context = CGContext(
        data: nil,
        width: size,
        height: size,
        bitsPerComponent: 8,
        bytesPerRow: 0,
        space: colorSpace,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    ) else {
        fatalError("Could not create a \(size) px bitmap")
    }
    return context
}

func gradient(_ colors: [CGColor], locations: [CGFloat]) -> CGGradient {
    guard let result = CGGradient(colorsSpace: colorSpace, colors: colors as CFArray, locations: locations) else {
        fatalError("Could not create an icon gradient")
    }
    return result
}

func drawTile(in context: CGContext) {
    let frame = CGRect(x: 62, y: 66, width: 900, height: 900)
    let tile = CGPath(roundedRect: frame, cornerWidth: 208, cornerHeight: 208, transform: nil)

    context.saveGState()
    context.setShadow(offset: CGSize(width: 0, height: -18), blur: 35, color: color(0x081524, alpha: 0.38))
    context.setFillColor(color(0x101D36))
    context.addPath(tile)
    context.fillPath()
    context.restoreGState()

    context.saveGState()
    context.addPath(tile)
    context.clip()
    context.drawLinearGradient(
        gradient([color(0x264770), color(0x162C49), color(0x0B172D)], locations: [0, 0.55, 1]),
        start: CGPoint(x: 170, y: 900), end: CGPoint(x: 860, y: 115),
        options: [.drawsBeforeStartLocation, .drawsAfterEndLocation]
    )
    let relayGlow = CGPoint(x: 789, y: 700)
    context.drawRadialGradient(
        gradient([color(0x41DFC1, alpha: 0.20), color(0x41DFC1, alpha: 0)], locations: [0, 1]),
        startCenter: relayGlow, startRadius: 0, endCenter: relayGlow, endRadius: 410, options: []
    )
    context.restoreGState()

    let edge = CGPath(roundedRect: frame.insetBy(dx: 4, dy: 4), cornerWidth: 204, cornerHeight: 204, transform: nil)
    context.setStrokeColor(color(0xD1EBFA, alpha: 0.27))
    context.setLineWidth(6)
    context.addPath(edge)
    context.strokePath()
}

// Match the clamshell silhouette in MenuBarGlyph in a 24-point drawing area.
func drawMark(in context: CGContext) {
    context.saveGState()
    context.translateBy(x: 128, y: 896)
    context.scaleBy(x: 32, y: -32)
    context.setLineCap(.round)
    context.setLineJoin(.round)
    context.setLineWidth(1.9)
    context.setStrokeColor(color(0xE2F2F7))
    context.setFillColor(color(0xBCE9F0, alpha: 0.17))

    context.move(to: CGPoint(x: 3.2, y: 15.4))
    context.addLine(to: CGPoint(x: 20.8, y: 15.4))
    context.addQuadCurve(to: CGPoint(x: 18.5, y: 18.4), control: CGPoint(x: 20.7, y: 18.4))
    context.addLine(to: CGPoint(x: 5.5, y: 18.4))
    context.addQuadCurve(to: CGPoint(x: 3.2, y: 15.4), control: CGPoint(x: 3.3, y: 18.4))
    context.closePath()
    context.drawPath(using: .fillStroke)

    context.move(to: CGPoint(x: 3.2, y: 15.4))
    context.addLine(to: CGPoint(x: 5.4, y: 8.7))
    context.addQuadCurve(to: CGPoint(x: 7.5, y: 7.7), control: CGPoint(x: 6, y: 7.2))
    context.addLine(to: CGPoint(x: 14.2, y: 10.4))
    context.strokePath()

    context.setStrokeColor(color(0x70F5CA))
    context.setLineWidth(2.1)
    context.move(to: CGPoint(x: 15.6, y: 6.5))
    context.addLine(to: CGPoint(x: 21, y: 6.5))
    context.move(to: CGPoint(x: 18.7, y: 4.2))
    context.addLine(to: CGPoint(x: 21, y: 6.5))
    context.addLine(to: CGPoint(x: 18.7, y: 8.8))
    context.strokePath()
    context.restoreGState()
}

func writePNG(_ artwork: CGImage, size: Int, at url: URL) throws {
    let context = bitmap(size: size)
    context.interpolationQuality = .high
    context.draw(artwork, in: CGRect(x: 0, y: 0, width: size, height: size))
    guard let image = context.makeImage(),
          let data = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]) else {
        fatalError("Could not encode \(url.lastPathComponent)")
    }
    try data.write(to: url, options: .atomic)
}

let artworkContext = bitmap(size: canvasSize)
drawTile(in: artworkContext)
drawMark(in: artworkContext)
guard let artwork = artworkContext.makeImage() else {
    fatalError("Could not read the rendered icon")
}

for size in [16, 32, 128, 256, 512] {
    try writePNG(artwork, size: size, at: appIcons.appendingPathComponent("app-icon-\(size).png"))
    try writePNG(artwork, size: size * 2, at: appIcons.appendingPathComponent("app-icon-\(size)@2x.png"))
}
for size in [256, 512] {
    try writePNG(artwork, size: size, at: appGlyphs.appendingPathComponent("lidrelay-\(size).png"))
}
