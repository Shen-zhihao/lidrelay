// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "RelayNestNative",
    platforms: [.macOS("26.0")],
    targets: [
        .target(name: "RelayNestNative"),
        .testTarget(name: "RelayNestNativeTests", dependencies: ["RelayNestNative"])
    ],
    swiftLanguageModes: [.v5]
)
