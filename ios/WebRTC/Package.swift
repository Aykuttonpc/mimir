// swift-tools-version:5.9
import PackageDescription

// Resmî sürüm, özetiyle sabit; indirilen dosya değişirse derleme durur.
let package = Package(
    name: "WebRTC",
    platforms: [.iOS(.v17)],
    products: [.library(name: "WebRTC", targets: ["WebRTC"])],
    targets: [
        .binaryTarget(
            name: "WebRTC",
            url: "https://github.com/webrtc-sdk/Specs/releases/download/150.7871.10/WebRTC.xcframework.zip",
            checksum: "932388d130d5ff97adcee4a03f217a66f5ed24826d498e41bf4f45875e3bd572"
        ),
    ]
)
