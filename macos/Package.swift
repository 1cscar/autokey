// swift-tools-version: 6.0
import Foundation
import PackageDescription

// The Rust core is linked as the static library `cargo build --release -p core` produces
// (docs/spec/macos-shell.md §1). Linking the archive by its full path, rather than `-lcore`
// with a search path, means no other libcore.dylib or .a anywhere on the search path can be
// picked up instead. scripts/build-app.sh builds it first; `swift test` needs it built too.
let repoRoot = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().path
let libcore = repoRoot + "/target/release/libcore.a"

let package = Package(
    name: "Shanjie",
    platforms: [.macOS("14.0")],
    // Only autokey 更新.app links it (docs/spec/macos-autokey.md §2): the input method itself has no network code.
    dependencies: [.package(url: "https://github.com/sparkle-project/Sparkle", exact: "2.11.0")],
    targets: [
        // Header-only module over core/include/shanjie.h; see Sources/CShanjie/module.modulemap.
        .systemLibrary(name: "CShanjie", path: "Sources/CShanjie"),
        // What the settings program and the input method share without the core (SETTINGS-PROC-1 §1.1): the setting value types,
        // the fixed strings, the candidate bar's cells and glass, the wire protocol and the settings view model. AppKit only: no
        // libcore, no SwiftUI (the input method links it and must stay free of SwiftUI, A2).
        .target(name: "ShanjieSettingsKit"),
        .target(
            name: "ShanjieKit",
            dependencies: ["CShanjie", "ShanjieSettingsKit"],
            // Accelerate: core/src/tinylm.rs declares its symbols, and Rust's #[link(kind = "framework")] does not travel in the staticlib.
            linkerSettings: [.unsafeFlags([libcore]), .linkedFramework("Accelerate")]
        ),
        // TIS registration shared by `shanjie install` and the installer (docs/spec/install-and-update.md §5). ShanjieKit stays free of TIS.
        .target(
            name: "ShanjieInstall",
            dependencies: ["UpdateHost"],
            linkerSettings: [.linkedFramework("Carbon")]
        ),
        .executableTarget(
            name: "Shanjie",
            dependencies: ["ShanjieKit", "ShanjieInstall"],
            // The IMK glue only: IMKInputController's overrides cannot be main-actor isolated in
            // the Swift 6 mode, so the main-thread requirement is checked at run time instead
            // (MainActor.assumeIsolated). ShanjieKit and the tests stay in the Swift 6 mode.
            swiftSettings: [.swiftLanguageMode(.v5)],
            linkerSettings: [.linkedFramework("Carbon"), .linkedFramework("InputMethodKit")]
        ),
        // autokey 設定.app (SETTINGS-PROC-1), embedded at Contents/Helpers of the input method: the settings window, SwiftUI, in its own
        // process. No libcore (scripts/check-app.sh checks it).
        .executableTarget(
            name: "ShanjieSettings",
            dependencies: ["ShanjieSettingsKit"],
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
        // 安裝 autokey.app; AppKit only, the window is built in code.
        .executableTarget(
            name: "ShanjieInstaller",
            dependencies: ["ShanjieInstall"],
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
        .executableTarget(
            name: "ShanjieEnable",
            dependencies: ["ShanjieInstall"]
        ),
        // autokey 更新.app (docs/spec/macos-autokey.md §2), at Contents/Helpers of the input method: the only program that connects.
        .executableTarget(
            name: "ShanjieUpdater",
            dependencies: ["UpdateHost", .product(name: "Sparkle", package: "Sparkle")],
            swiftSettings: [.swiftLanguageMode(.v5)],
            linkerSettings: [.unsafeFlags(["-Xlinker", "-rpath", "-Xlinker", "@executable_path/../Frameworks"])]
        ),
        // Which input method bundle a helper belongs to (docs/spec/install-and-update.md §6.3); Foundation only.
        .target(name: "UpdateHost"),
        .testTarget(name: "UpdateHostTests", dependencies: ["UpdateHost"]),
        .testTarget(name: "ShanjieKitTests", dependencies: ["ShanjieKit", "ShanjieSettingsKit"]),
        .testTarget(name: "ShanjieInstallTests", dependencies: ["ShanjieInstall"]),
    ]
)
