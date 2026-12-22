import XCTest
@testable import UpdateHost

final class UpdateHostTests: XCTestCase {
    private var tmp: URL!
    private var root: String!

    override func setUpWithError() throws {
        // realpath of the temp dir: /var is a symlink to /private/var on macOS.
        let base = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: base, withIntermediateDirectories: true)
        tmp = URL(fileURLWithPath: String(cString: realpath(base.path, nil)!))
        root = tmp.path + "/Input Methods"
        try FileManager.default.createDirectory(atPath: root, withIntermediateDirectories: true)
    }

    override func tearDownWithError() throws { try? FileManager.default.removeItem(at: tmp) }

    /// Makes `<dir>/<name>/Contents/Helpers/autokey 更新.app` and returns the helper's URL.
    @discardableResult
    private func helper(in dir: String, _ name: String) throws -> URL {
        let h = URL(fileURLWithPath: dir).appendingPathComponent(name + "/Contents/Helpers/autokey 更新.app")
        try FileManager.default.createDirectory(at: h, withIntermediateDirectories: true)
        return h
    }

    func testAllowedHostsAreAccepted() throws {
        for name in UpdateHost.appNames {
            let h = try helper(in: root, name)
            XCTAssertEqual(UpdateHost.host(helper: h, roots: [root])?.path, root + "/" + name)
        }
    }

    func testRootsAreTheSystemAndTheUserFolder() {
        XCTAssertEqual(UpdateHost.roots(home: "/Users/a"), ["/Library/Input Methods", "/Users/a/Library/Input Methods"])
    }

    func testACopyElsewhereIsRejected() throws {
        XCTAssertNil(UpdateHost.host(helper: try helper(in: tmp.path + "/Desktop", "autokey.app"), roots: [root]))
        XCTAssertNil(UpdateHost.host(helper: try helper(in: root + "/sub", "autokey.app"), roots: [root]), "not directly in the folder")
    }

    func testAnotherAppNameInTheRightFolderIsRejected() throws {
        XCTAssertNil(UpdateHost.host(helper: try helper(in: root, "別的.app"), roots: [root]))
    }

    func testAHelperThatIsNotNestedThreeDeepIsRejected() throws {
        let h = URL(fileURLWithPath: root + "/autokey.app")  // the host itself as "helper": three levels up is not the folder
        try FileManager.default.createDirectory(at: h, withIntermediateDirectories: true)
        XCTAssertNil(UpdateHost.host(helper: h, roots: [root]))
    }

    func testASymlinkIsResolvedByRealpath() throws {
        // A link in the allowed folder that leads out of it: the real path is elsewhere.
        let real = try helper(in: tmp.path + "/elsewhere", "autokey.app").deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        try FileManager.default.createSymbolicLink(atPath: root + "/autokey.app", withDestinationPath: real.path)
        let viaLink = URL(fileURLWithPath: root + "/autokey.app/Contents/Helpers/autokey 更新.app")
        XCTAssertNil(UpdateHost.host(helper: viaLink, roots: [root]))
        // A link from elsewhere that leads into the allowed folder resolves to the allowed path.
        let h = try helper(in: root, "autokey-dev.app")
        try FileManager.default.createSymbolicLink(atPath: tmp.path + "/link.app", withDestinationPath: root + "/autokey-dev.app")
        let via = URL(fileURLWithPath: tmp.path + "/link.app/Contents/Helpers/autokey 更新.app")
        XCTAssertEqual(UpdateHost.host(helper: via, roots: [root])?.path, root + "/autokey-dev.app")
        _ = h
    }

    /// Both places (the system's and the user's folder, here two temporary roots standing in for them) with both names.
    func testBothRootsWithBothNames() throws {
        let system = tmp.path + "/system/Library/Input Methods", user = tmp.path + "/home/Library/Input Methods"
        for r in [system, user] {
            for name in UpdateHost.appNames {
                let h = try helper(in: r, name)
                XCTAssertEqual(UpdateHost.host(helper: h, roots: [system, user])?.path, r + "/" + name)
            }
        }
    }

    /// Copies a sandboxed caller could make (its container) or a user could (the Desktop) are not installed copies.
    func testContainerAndDesktopCopiesAreRejected() throws {
        let home = tmp.path + "/home"
        let roots = UpdateHost.roots(home: home)
        for dir in [home + "/Library/Containers/io.github.1cscar.inputmethod.autokey/Data/Library/Input Methods",
                    home + "/Library/Containers/io.github.1cscar.inputmethod.autokey/Data", home + "/Desktop"] {
            XCTAssertNil(UpdateHost.host(helper: try helper(in: dir, "autokey.app"), roots: roots), dir)
        }
        XCTAssertEqual(UpdateHost.host(helper: try helper(in: home + "/Library/Input Methods", "autokey.app"), roots: roots)?.path,
                       home + "/Library/Input Methods/autokey.app", "the control: the same home's real folder passes")
    }

    /// A home that is a prefix of another (`/Users/a` and `/Users/ab`) gives the other no way in.
    func testHomePrefixBoundary() throws {
        let a = tmp.path + "/a", ab = tmp.path + "/ab"
        let h = try helper(in: ab + "/Library/Input Methods", "autokey.app")
        XCTAssertNil(UpdateHost.host(helper: h, roots: UpdateHost.roots(home: a)))
        XCTAssertNotNil(UpdateHost.host(helper: h, roots: UpdateHost.roots(home: ab)))
    }

    /// A home given through a symlink or with a trailing slash yields the real folder, so an installed copy still matches.
    func testRootsResolveTheHome() throws {
        let home = tmp.path + "/realhome"
        try FileManager.default.createDirectory(atPath: home, withIntermediateDirectories: true)
        try FileManager.default.createSymbolicLink(atPath: tmp.path + "/linkhome", withDestinationPath: home)
        for given in [tmp.path + "/linkhome", tmp.path + "/linkhome/", home + "/"] {
            XCTAssertEqual(UpdateHost.roots(home: given), ["/Library/Input Methods", home + "/Library/Input Methods"], given)
        }
        XCTAssertEqual(UpdateHost.roots(home: "/nonexistent/x/"), ["/Library/Input Methods", "/nonexistent/x/Library/Input Methods"])
        let h = try helper(in: home + "/Library/Input Methods", "autokey.app")
        XCTAssertNotNil(UpdateHost.host(helper: h, roots: UpdateHost.roots(home: tmp.path + "/linkhome")))
    }

    // docs/spec/macos-autokey.md §2
    func testTheFeedIsHttpsOrThisMac() {
        for ok in ["https://example.com/f.xml", "http://127.0.0.1:8000/f.xml"] { XCTAssertEqual(UpdateHost.feedURL(info: ["SUFeedURL": ok]), ok) }
        for bad in ["http://example.com/f.xml", "http://127.0.0.1.example.com/f.xml", "file:///tmp/f.xml", "https:///f.xml", ""] {
            XCTAssertNil(UpdateHost.feedURL(info: ["SUFeedURL": bad]), bad)
        }
        XCTAssertNil(UpdateHost.feedURL(info: [:]))
        XCTAssertNil(UpdateHost.feedURL(info: nil))
        XCTAssertNil(UpdateHost.feedURL(info: ["SUFeedURL": 1]))
    }

    func testOnlyApplicationsAreInstalled() {
        XCTAssertTrue(UpdateHost.allowsInstall(type: "application"))
        for t in ["package", "interactive-package", ""] { XCTAssertFalse(UpdateHost.allowsInstall(type: t)) }
    }

    func testTheWindowWaitsUntilNobodyTypes() {
        XCTAssertEqual(UpdateHost.wait(idle: 0, waited: 0), .wait)
        XCTAssertEqual(UpdateHost.wait(idle: 7.9, waited: 100), .wait)
        XCTAssertEqual(UpdateHost.wait(idle: 8, waited: 0), .show)
        XCTAssertEqual(UpdateHost.wait(idle: 1, waited: 3600), .giveUp)
        XCTAssertEqual(UpdateHost.wait(idle: 60, waited: 7200), .show)
    }
}
