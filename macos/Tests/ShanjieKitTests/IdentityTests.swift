import XCTest

/// autokey keeps nothing of BopoMola's identity: its bundle IDs, signing team, update source and site must not come back with a change taken from
/// upstream. The name may appear only where its origin is credited or its published models are named.
final class IdentityTests: XCTestCase {
    private static let banned = ["com.nyanako", "2LJ882GPY8", "BopoMola/main", "bopomola.dev", "cM3S7qQf78Hi2yH5gwD"]

    private func files(_ folder: String, _ kinds: Set<String>) throws -> [URL] {
        let root = TestData.repo.appendingPathComponent(folder)
        let all = try XCTUnwrap(FileManager.default.enumerator(at: root, includingPropertiesForKeys: nil)).compactMap { $0 as? URL }
        return all.filter { kinds.contains($0.pathExtension) }
    }

    func testNoUpstreamIdentityInTheMacProgram() throws {
        var urls = try files("macos/Sources", ["swift", "modulemap"])
        XCTAssertGreaterThan(urls.count, 30)
        urls += ["macos/Package.swift", "scripts/build-app.sh", "scripts/build-installer.sh", "scripts/install-ime.sh"]
            .map { TestData.repo.appendingPathComponent($0) }
        for url in urls {
            let text = try String(contentsOf: url, encoding: .utf8)
            for word in Self.banned { XCTAssertFalse(text.contains(word), "\(word) in \(url.lastPathComponent)") }
        }
    }

    func testTheBundleIsAutokeyWithoutTheNetwork() throws {
        let build = try String(contentsOf: TestData.repo.appendingPathComponent("scripts/build-app.sh"), encoding: .utf8)
        XCTAssertTrue(build.contains("io.github.1cscar.inputmethod.autokey"))
        XCTAssertFalse(build.contains("com.apple.security.network"))
    }

    /// docs/spec/macos-autokey.md §2: only autokey 更新.app can connect.
    func testOnlyTheUpdaterHasNetworkCode() throws {
        for url in try files("macos/Sources", ["swift"]) where !url.path.contains("/ShanjieUpdater/") {
            let text = try String(contentsOf: url, encoding: .utf8)
            for word in ["import Sparkle", "URLSession", "import Network", "NWConnection"] {
                XCTAssertFalse(text.contains(word), "\(word) in \(url.lastPathComponent)")
            }
        }
        let package = try String(contentsOf: TestData.repo.appendingPathComponent("macos/Package.swift"), encoding: .utf8)
        XCTAssertEqual(package.components(separatedBy: ".product(name: \"Sparkle\"").count, 2)
    }
}
