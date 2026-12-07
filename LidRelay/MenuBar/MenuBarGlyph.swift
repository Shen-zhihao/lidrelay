import SwiftUI

/// One monochrome drawing for the menu-bar template, style picker, and session control.
struct MenuBarGlyph: View {
    let style: MenuBarIconStyle
    var tint: Color = .primary

    var body: some View {
        Canvas { context, size in
            let side = min(size.width, size.height)
            var drawing = context
            drawing.translateBy(x: (size.width - side) / 2, y: (size.height - side) / 2)
            drawing.scaleBy(x: side / 24, y: side / 24)
            drawing.stroke(
                path,
                with: .color(tint),
                style: StrokeStyle(lineWidth: 1.9, lineCap: .round, lineJoin: .round)
            )
        }
    }

    private var path: Path {
        var path = Path()
        switch style {
        case .clamshell:
            path.move(to: CGPoint(x: 3.2, y: 15.4))
            path.addLine(to: CGPoint(x: 5.4, y: 8.7))
            path.addQuadCurve(to: CGPoint(x: 7.5, y: 7.7), control: CGPoint(x: 6, y: 7.2))
            path.addLine(to: CGPoint(x: 14.2, y: 10.4))

            path.move(to: CGPoint(x: 3.2, y: 15.4))
            path.addLine(to: CGPoint(x: 20.8, y: 15.4))
            path.addQuadCurve(to: CGPoint(x: 18.5, y: 18.4), control: CGPoint(x: 20.7, y: 18.4))
            path.addLine(to: CGPoint(x: 5.5, y: 18.4))
            path.addQuadCurve(to: CGPoint(x: 3.2, y: 15.4), control: CGPoint(x: 3.3, y: 18.4))
            path.closeSubpath()

            path.move(to: CGPoint(x: 15.6, y: 6.5))
            path.addLine(to: CGPoint(x: 21, y: 6.5))
            path.move(to: CGPoint(x: 18.7, y: 4.2))
            path.addLine(to: CGPoint(x: 21, y: 6.5))
            path.addLine(to: CGPoint(x: 18.7, y: 8.8))
        case .play:
            path.addRoundedRect(in: CGRect(x: 3.4, y: 4.2, width: 17.2, height: 15.6),
                                cornerSize: CGSize(width: 4, height: 4))
            path.move(to: CGPoint(x: 10, y: 8.5))
            path.addLine(to: CGPoint(x: 15.2, y: 12))
            path.addLine(to: CGPoint(x: 10, y: 15.5))
            path.closeSubpath()
        case .pulse:
            path.move(to: CGPoint(x: 2.8, y: 12))
            path.addLine(to: CGPoint(x: 6.8, y: 12))
            path.addLine(to: CGPoint(x: 9.5, y: 6.2))
            path.addLine(to: CGPoint(x: 13, y: 17.6))
            path.addLine(to: CGPoint(x: 15.8, y: 12))
            path.addLine(to: CGPoint(x: 21.2, y: 12))
        }
        return path
    }
}

@MainActor
enum MenuBarGlyphRenderer {
    static func image(_ style: MenuBarIconStyle, pointSize: CGFloat = 18) -> NSImage {
        let renderer = ImageRenderer(
            content: MenuBarGlyph(style: style, tint: .black).frame(width: pointSize, height: pointSize)
        )
        renderer.scale = 2
        let image = renderer.nsImage ?? NSImage()
        image.isTemplate = true
        return image
    }
}

struct MenuBarGlyphPicker: View {
    @Binding var selection: MenuBarIconStyle

    var body: some View {
        MacSegmentedControl(selection: $selection, values: MenuBarIconStyle.allCases) { style, selected in
            MenuBarGlyph(style: style, tint: selected ? .accentColor : .secondary)
                .frame(width: 22, height: 22)
                .accessibilityLabel(style.displayName)
        }
    }
}
