#!/usr/bin/env swift
import AppKit

let fileManager = FileManager.default
let root = URL(fileURLWithPath: fileManager.currentDirectoryPath, isDirectory: true)
let icons = root.appendingPathComponent("src-tauri/icons", isDirectory: true)
let publicAssets = root.appendingPathComponent("public", isDirectory: true)
let scratch = fileManager.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
let iconset = scratch.appendingPathComponent("RelayNest.iconset", isDirectory: true)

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

func gradient(_ colors: [CGColor]) -> CGGradient {
    guard let gradient = CGGradient(colorsSpace: colorSpace, colors: colors as CFArray, locations: nil) else {
        fatalError("Could not create an icon gradient")
    }
    return gradient
}

func render(size: Int, drawingSize: CGFloat, draw: (CGContext) -> Void) -> Data {
    guard
        let context = CGContext(
            data: nil,
            width: size,
            height: size,
            bitsPerComponent: 8,
            bytesPerRow: 0,
            space: colorSpace,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        )
    else {
        fatalError("Could not create a \(size) px bitmap")
    }

    let scale = CGFloat(size) / drawingSize
    context.translateBy(x: 0, y: CGFloat(size))
    context.scaleBy(x: scale, y: -scale)
    draw(context)

    guard let image = context.makeImage(),
        let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])
    else {
        fatalError("Could not encode a \(size) px PNG")
    }
    return png
}

func drawTile(in context: CGContext) {
    let frame = CGRect(x: 6, y: 6, width: 88, height: 88)
    let tile = CGPath(roundedRect: frame, cornerWidth: 21, cornerHeight: 21, transform: nil)

    context.saveGState()
    context.setShadow(offset: CGSize(width: 0, height: -1.2), blur: 2.5, color: color(0x061022, alpha: 0.36))
    context.setFillColor(color(0x101E33))
    context.addPath(tile)
    context.fillPath()
    context.restoreGState()

    context.saveGState()
    context.addPath(tile)
    context.clip()
    context.drawLinearGradient(
        gradient([color(0x203B57), color(0x14283D), color(0x0A1527)]),
        start: CGPoint(x: 13, y: 11), end: CGPoint(x: 91, y: 95),
        options: [.drawsBeforeStartLocation, .drawsAfterEndLocation]
    )
    context.restoreGState()

    let rim = CGPath(
        roundedRect: frame.insetBy(dx: 0.55, dy: 0.55), cornerWidth: 20.5, cornerHeight: 20.5, transform: nil)
    context.addPath(rim)
    context.setStrokeColor(color(0x82BBE0, alpha: 0.34))
    context.setLineWidth(1.1)
    context.strokePath()
}

func drawRelayMark(in context: CGContext) {
    let upperTrack = CGMutablePath()
    upperTrack.move(to: CGPoint(x: 23, y: 44))
    upperTrack.addLine(to: CGPoint(x: 37, y: 44))
    upperTrack.addQuadCurve(to: CGPoint(x: 45, y: 40.5), control: CGPoint(x: 41.5, y: 44))
    upperTrack.addLine(to: CGPoint(x: 55.5, y: 30.5))
    upperTrack.addQuadCurve(to: CGPoint(x: 63.5, y: 27), control: CGPoint(x: 59, y: 27))
    upperTrack.addLine(to: CGPoint(x: 76, y: 27))

    let lowerTrack = CGMutablePath()
    lowerTrack.move(to: CGPoint(x: 23, y: 73))
    lowerTrack.addLine(to: CGPoint(x: 37, y: 73))
    lowerTrack.addQuadCurve(to: CGPoint(x: 45, y: 69.5), control: CGPoint(x: 41.5, y: 73))
    lowerTrack.addLine(to: CGPoint(x: 60.5, y: 54.5))
    lowerTrack.addQuadCurve(to: CGPoint(x: 68.5, y: 51), control: CGPoint(x: 64, y: 51))
    lowerTrack.addLine(to: CGPoint(x: 77, y: 51))

    let junction = CGPoint(x: 54.5, y: 60.3)
    context.setStrokeColor(color(0x43D7C1))
    context.setLineWidth(5.25)
    context.setLineCap(.round)
    context.move(to: CGPoint(x: 43.3, y: 42.2))
    context.addQuadCurve(to: junction, control: CGPoint(x: 47.5, y: 52))
    context.strokePath()

    context.saveGState()
    context.addPath(upperTrack.copy(strokingWithWidth: 7.5, lineCap: .round, lineJoin: .round, miterLimit: 0))
    context.addPath(lowerTrack.copy(strokingWithWidth: 7.5, lineCap: .round, lineJoin: .round, miterLimit: 0))
    context.clip()
    context.drawLinearGradient(
        gradient([color(0x47CFF8), color(0x81FFD3)]),
        start: CGPoint(x: 20, y: 70), end: CGPoint(x: 80, y: 30),
        options: [.drawsBeforeStartLocation, .drawsAfterEndLocation]
    )
    context.restoreGState()

    context.setFillColor(color(0xBAFFE1))
    context.fillEllipse(in: CGRect(x: junction.x - 5.25, y: junction.y - 5.25, width: 10.5, height: 10.5))
}

func drawLid(in context: CGContext) {
    context.move(to: CGPoint(x: 3.4, y: 12.1))
    context.addLine(to: CGPoint(x: 5.4, y: 6.2))
    context.addQuadCurve(to: CGPoint(x: 7.5, y: 5.3), control: CGPoint(x: 5.9, y: 4.9))
    context.addLine(to: CGPoint(x: 14.1, y: 7.6))
    context.move(to: CGPoint(x: 3.4, y: 12.1))
    context.addLine(to: CGPoint(x: 16.6, y: 12.1))
    context.addQuadCurve(to: CGPoint(x: 14.4, y: 15.4), control: CGPoint(x: 16.1, y: 15.4))
    context.addLine(to: CGPoint(x: 5.6, y: 15.4))
    context.addQuadCurve(to: CGPoint(x: 3.4, y: 12.1), control: CGPoint(x: 3.9, y: 15.4))
    context.strokePath()

    context.fillEllipse(in: CGRect(x: 12.8, y: 6.3, width: 2.6, height: 2.6))
}

func drawPlay(in context: CGContext) {
    context.move(to: CGPoint(x: 6, y: 4.7))
    context.addQuadCurve(to: CGPoint(x: 7.5, y: 3.8), control: CGPoint(x: 6, y: 3))
    context.addLine(to: CGPoint(x: 16.3, y: 9.1))
    context.addQuadCurve(to: CGPoint(x: 16.3, y: 10.9), control: CGPoint(x: 17.9, y: 10))
    context.addLine(to: CGPoint(x: 7.5, y: 16.2))
    context.addQuadCurve(to: CGPoint(x: 6, y: 15.3), control: CGPoint(x: 6, y: 17))
    context.closePath()
    context.fillPath()
}

func drawPulse(in context: CGContext) {
    context.move(to: CGPoint(x: 2.4, y: 10.4))
    context.addLine(to: CGPoint(x: 6.1, y: 10.4))
    context.addLine(to: CGPoint(x: 8.7, y: 5.1))
    context.addLine(to: CGPoint(x: 11.7, y: 14.9))
    context.addLine(to: CGPoint(x: 14.1, y: 10.4))
    context.addLine(to: CGPoint(x: 17.6, y: 10.4))
    context.strokePath()
}

// Windows ICO stores a directory followed by the PNG bytes for each size.
func makeICO(from images: [(size: Int, png: Data)]) -> Data {
    func littleEndianBytes<T: FixedWidthInteger>(_ value: T) -> Data {
        withUnsafeBytes(of: value.littleEndian) { Data($0) }
    }

    var data = Data([0, 0, 1, 0])
    data.append(littleEndianBytes(UInt16(images.count)))
    var offset = 6 + images.count * 16

    for image in images {
        let dimension = UInt8(truncatingIfNeeded: image.size)
        data.append(contentsOf: [dimension, dimension, 0, 0])
        data.append(littleEndianBytes(UInt16(1)))
        data.append(littleEndianBytes(UInt16(32)))
        data.append(littleEndianBytes(UInt32(image.png.count)))
        data.append(littleEndianBytes(UInt32(offset)))
        offset += image.png.count
    }

    for image in images {
        data.append(image.png)
    }
    return data
}

try fileManager.createDirectory(at: icons, withIntermediateDirectories: true)
try fileManager.createDirectory(at: publicAssets, withIntermediateDirectories: true)
try fileManager.createDirectory(at: iconset, withIntermediateDirectories: true)
defer { try? fileManager.removeItem(at: scratch) }

func appImage(size: Int) -> Data {
    render(size: size, drawingSize: 100) { context in
        drawTile(in: context)
        drawRelayMark(in: context)
    }
}

for (filename, size) in [("32x32.png", 32), ("128x128.png", 128), ("128x128@2x.png", 256), ("icon.png", 512)] {
    try appImage(size: size).write(to: icons.appendingPathComponent(filename), options: .atomic)
}
try appImage(size: 256).write(to: publicAssets.appendingPathComponent("relaynest.png"), options: .atomic)

for size in [16, 32, 128, 256, 512] {
    try appImage(size: size).write(to: iconset.appendingPathComponent("icon_\(size)x\(size).png"))
    try appImage(size: size * 2).write(to: iconset.appendingPathComponent("icon_\(size)x\(size)@2x.png"))
}
let iconutil = Process()
iconutil.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
iconutil.arguments = ["--convert", "icns", "--output", icons.appendingPathComponent("icon.icns").path, iconset.path]
try iconutil.run()
iconutil.waitUntilExit()
guard iconutil.terminationStatus == 0 else {
    fatalError("iconutil could not create the macOS icon")
}

let icoImages = [16, 24, 32, 48, 64, 128, 256].map { (size: $0, png: appImage(size: $0)) }
try makeICO(from: icoImages).write(to: icons.appendingPathComponent("icon.ico"), options: .atomic)

let trays: [(name: String, draw: (CGContext) -> Void)] = [("lid", drawLid), ("play", drawPlay), ("pulse", drawPulse)]
for tray in trays {
    func drawGlyph(in context: CGContext, ink: CGColor, lineWidth: CGFloat) {
        context.setFillColor(ink)
        context.setStrokeColor(ink)
        context.setLineCap(.round)
        context.setLineJoin(.round)
        context.setLineWidth(lineWidth)
        tray.draw(context)
    }

    let template = render(size: 40, drawingSize: 20) { context in
        drawGlyph(in: context, ink: color(0x000000), lineWidth: 1.8)
    }
    try template.write(to: icons.appendingPathComponent("tray-\(tray.name).png"), options: .atomic)

    let colored = render(size: 40, drawingSize: 20) { context in
        let frame = CGRect(x: 1, y: 1, width: 18, height: 18)
        context.setFillColor(color(0x9EC4D5))
        context.addPath(CGPath(roundedRect: frame, cornerWidth: 4.5, cornerHeight: 4.5, transform: nil))
        context.fillPath()

        let inset = frame.insetBy(dx: 1.15, dy: 1.15)
        context.setFillColor(color(0x101E33))
        context.addPath(CGPath(roundedRect: inset, cornerWidth: 3.4, cornerHeight: 3.4, transform: nil))
        context.fillPath()

        context.translateBy(x: 2.1, y: 2.1)
        context.scaleBy(x: 0.79, y: 0.79)
        drawGlyph(in: context, ink: color(0x73F4D0), lineWidth: 2.1)
    }
    try colored.write(to: icons.appendingPathComponent("tray-\(tray.name)-color.png"), options: .atomic)
}
