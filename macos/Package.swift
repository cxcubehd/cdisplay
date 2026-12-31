// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "cdisplay",
    platforms: [.macOS(.v14)],
    targets: [.executableTarget(name: "cdisplay", path: "Sources")]
)
