// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "SwiftlyDesign",
    platforms: [.iOS(.v18), .macOS(.v14), .tvOS(.v18)],
    products: [.library(name: "SwiftlyDesign", targets: ["SwiftlyDesign"])],
    targets: [
        .target(
            name: "SwiftlyDesign",
            resources: [.copy("Resources/Fonts")]
        ),
        .testTarget(
            name: "SwiftlyDesignTests",
            dependencies: ["SwiftlyDesign"]
        ),
    ]
)
