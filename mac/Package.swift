// swift-tools-version:5.10
import PackageDescription

// Links the Rust speech core. scripts/build-app.sh builds it first and tells the linker where it is.

let package = Package(
    name: "Samo",
    platforms: [.macOS(.v14)],
    targets: [
        .target(name: "CSamo"),
        .executableTarget(
            name: "Samo",
            dependencies: ["CSamo"],
            linkerSettings: [.linkedLibrary("samo_core")]
        ),
        .testTarget(name: "SamoTests", dependencies: ["Samo"]),
    ]
)
