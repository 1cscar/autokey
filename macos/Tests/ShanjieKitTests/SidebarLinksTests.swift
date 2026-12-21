import XCTest
@testable import ShanjieKit
@testable import ShanjieSettingsKit

/// docs/spec/macos-shell.md §9.2 左欄頁尾: the icon-only link: this project, never the upstream site or its sponsor page.
final class SidebarLinksTests: XCTestCase {
    func testTheOnlyLinkIsThisProject() {
        XCTAssertEqual(SidebarLinks.all, [
            .init(name: "GitHub", symbol: "chevron.left.forwardslash.chevron.right", url: "https://github.com/1cscar/autokey"),
        ])
    }

    func testEveryURLParses() {
        for item in SidebarLinks.all { XCTAssertNotNil(URL(string: item.url), item.name) }
    }
}
