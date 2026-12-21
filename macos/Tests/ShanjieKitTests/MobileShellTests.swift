import AppKit
import XCTest
@testable import ShanjieKit
@testable import ShanjieSettingsKit

/// Key scheme 3 in the Mac shell (docs/spec/mobile-scheme.md): what reaches the core and what stays the app's. The candidates and the states are the
/// core's (core/tests/engine_mobile_scheme.rs); the same keys are typed here.
@MainActor
final class MobileShellTests: XCTestCase {
    private var resources: URL!
    private var secure = false
    private var time: TimeInterval = 1000

    override func setUp() async throws { resources = try XCTUnwrap(TestData.resources()) }

    private func make(layout: String? = nil, store: MemoryMobileStore = MemoryMobileStore(mobile: nil), vertical: Bool = false,
                      words: UserWordsFile? = nil, half: MemoryHalfPunctStore = MemoryHalfPunctStore(),
                      bundle: String? = "com.apple.TextEdit") -> Controller {
        let shell = Shell(resources: resources, panel: FakePanel(), isSecureInput: { [unowned self] in secure },
                          layoutStore: MemoryLayoutStore(layout), learningDirectory: nil, dialogs: FakeDialogs(), demoteStore: MemoryDemoteStore(),
                          predictionStore: MemoryPredictionStore(), abbreviationStore: MemoryAbbreviationStore(),
                          englishStore: MemoryEnglishStore(), acgPackStore: MemoryAcgPackStore(),
                          quotePackStore: MemoryQuotePackStore(), glassTintStore: MemoryGlassTintStore(),
                          candidateOrientationStore: MemoryCandidateOrientationStore(vertical), rerankStore: MemoryRerankStore(false),
                          rerankRunner: HeldRerankRunner(), profileModeStore: MemoryProfileModeStore(), appProfileStore: MemoryAppProfileStore(),
                          spacingStore: MemorySpacingStore(), shiftToggleStore: MemoryShiftToggleStore(true),
                          halfPunctStore: half, mobileStore: store, userWords: words)
        shell.mouseAgo = { 1000 }
        shell.uptime = { [unowned self] in time }
        let c = Controller(shell, bundle: bundle)
        c.session.activate()
        return c
    }

    private func tapShift(_ c: Controller) {
        time += 5
        let down = NSEvent.ModifierFlags(rawValue: NSEvent.ModifierFlags.shift.rawValue | 0x2)
        _ = c.session.handle(Keys.event(56, flags: down, type: .flagsChanged, time: time))
        time += 0.1
        _ = c.session.handle(Keys.event(56, flags: [], type: .flagsChanged, time: time))
    }

    /// Letters as the system gives them, with the characters the keyboard made.
    @discardableResult
    private func english(_ c: Controller, _ text: String, caps: Bool = false) -> [Bool] {
        text.map { ch in
            let lower = Character(ch.lowercased())
            var flags: NSEvent.ModifierFlags = caps ? .capsLock : []
            if ch.isUppercase != caps, ch.isLetter { flags.insert(.shift) }
            return c.session.handle(Keys.event(Keys.code(for: lower), flags: flags, characters: String(ch), ignoring: String(lower)))
        }
    }

    private func press(_ c: Controller, _ code: UInt16, _ characters: String, flags: NSEvent.ModifierFlags = [], held: Bool = false) -> Bool {
        c.session.handle(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: 0, context: nil,
                                          characters: characters, charactersIgnoringModifiers: characters, isARepeat: held, keyCode: code)!)
    }

    private let tab: UInt16 = 48, down: UInt16 = 125, pageDown: UInt16 = 121, left: UInt16 = 123

    func testOnByDefaultAndTheFirstSymbolsAreEnough() {
        let store = MemoryMobileStore(mobile: nil)
        let c = make(store: store)
        XCTAssertTrue(c.session.shell.mobileOn)
        XCTAssertNil(store.mobile, "an untouched setting writes nothing")
        c.type("aw")
        XCTAssertEqual(c.client.marked, "ㄇㄊ")
        XCTAssertTrue(c.panel.visible && c.panel.items.contains("明天") && c.panel.items.count > 2, "\(c.panel.items)")
        XCTAssertEqual(c.panel.selected, -1)
        XCTAssertTrue(c.panel.preselects, "Space takes the first item, so the panel marks it")
        let first = c.panel.items[0]
        XCTAssertTrue(c.press(Keys.space))
        XCTAssertEqual(c.client.text, first)
        XCTAssertFalse(c.panel.visible)
        XCTAssertFalse(c.press(Keys.space), "nothing composed: Space is the app's")
    }

    func testTabMovesRightAndEnterDigitsAndClicksChoose() {
        let c = make()
        c.type("aw")
        let row = c.panel.items
        c.press(tab)
        XCTAssertEqual(c.panel.selected, 1)
        c.press(tab)
        XCTAssertEqual(c.panel.selected, 2)
        c.press(tab, flags: .shift)
        XCTAssertEqual(c.panel.selected, 1)
        c.press(Keys.space)
        var sent = row[1]
        XCTAssertEqual(c.client.text, sent)
        // The text in front orders the next row, so each one is read again.
        c.type("aw")
        c.press(tab)
        sent += c.panel.items[2]
        c.type("3")
        XCTAssertEqual(c.client.text, sent)
        c.type("aw")
        sent += c.panel.items[2]
        c.panel.click(2)
        XCTAssertEqual(c.client.text, sent)
        c.type("aw")
        c.press(Keys.enter)
        XCTAssertTrue(c.client.text.hasSuffix("ㄇㄊ"), "Enter without a choice sends the symbols")
    }

    func testDownOpensTheGridAndThePageKeysReachTheCore() {
        let c = make()
        c.type("a")
        c.press(down)
        XCTAssertEqual(c.panel.columns, 9)
        XCTAssertEqual(c.panel.selected, 0)
        XCTAssertTrue(c.press(pageDown))
        XCTAssertTrue(c.panel.first > 0 || c.panel.selected > 0)
        XCTAssertEqual(c.client.marked, "ㄇ")
    }

    func testCompleteZhuyinAndPinyin() {
        let c = make()
        c.type("au/6wu0'")
        XCTAssertEqual(c.client.marked, "明天")
        c.press(Keys.space)
        XCTAssertEqual(c.client.text, "明天")
        let p = make(layout: "pinyin")
        p.type("nihao")
        p.press(Keys.space)
        XCTAssertEqual(p.client.text, "你好")
    }

    /// Caps Lock on: the keys still type Zhuyin inside a composition, and macOS decides outside one.
    func testCapsLockInsideACompositionChangesNothing() {
        let c = make()
        c.type("a")
        c.type("w", flags: .capsLock)
        XCTAssertEqual(c.client.marked, "ㄇㄊ")
    }

    func testAHeldSpaceTypesNoSpacesAfterTheText() {
        let c = make()
        c.type("aw")
        XCTAssertTrue(press(c, Keys.space, " "))
        let text = c.client.text
        XCTAssertTrue(press(c, Keys.space, " ", held: true))
        XCTAssertTrue(press(c, Keys.space, " ", held: true))
        XCTAssertEqual(c.client.text, text)
        XCTAssertFalse(press(c, Keys.space, " "), "the next Space is a new one")
        XCTAssertFalse(press(c, Keys.space, " ", held: true), "and so are its repeats")
    }

    func testShortcutsStayTheApps() {
        let c = make()
        for flags: NSEvent.ModifierFlags in [.control, .command, [.command, .shift]] {
            XCTAssertFalse(c.press(Keys.code(for: ","), flags: flags))
            XCTAssertEqual(c.client.text, "")
        }
        c.type("aw")
        XCTAssertFalse(c.press(Keys.code(for: "a"), flags: .control))
        XCTAssertEqual(c.client.marked, "ㄇㄊ", "Control leaves the composition as it is")
        let marks = make(half: MemoryHalfPunctStore(ctrlPunct: true))
        XCTAssertTrue(marks.press(Keys.code(for: ","), flags: .control))
        XCTAssertEqual(marks.client.text, "，")
    }

    // MARK: English (§11)

    func testShiftGoesToEnglishAndAWordHasCandidates() {
        let c = make()
        tapShift(c)
        XCTAssertEqual(english(c, "tomor"), [true, true, true, true, true])
        XCTAssertEqual(c.client.marked, "tomor")
        XCTAssertEqual(Array(c.panel.items.prefix(2)), ["tomor", "tomorrow"])
        XCTAssertTrue(press(c, Keys.space, " "))
        XCTAssertEqual(c.client.text, "tomor ", "Space never changes the word")
        english(c, "tomor")
        XCTAssertTrue(press(c, tab, "\t"))
        XCTAssertTrue(press(c, Keys.space, " "))
        XCTAssertEqual(c.client.text, "tomor tomorrow ")
        english(c, "Tomor")
        XCTAssertEqual(c.panel.items[1], "Tomorrow")
        XCTAssertFalse(press(c, Keys.enter, "\r"), "Enter goes on to the app after the word")
        XCTAssertEqual(c.client.text, "tomor tomorrow Tomor")
        tapShift(c)
        c.type("aw")
        XCTAssertEqual(c.client.marked, "ㄇㄊ")
    }

    func testCapsLockGivesCapitalsAndShiftTurnsThemBack() {
        let c = make()
        tapShift(c)
        english(c, "ABc", caps: true)
        XCTAssertEqual(c.client.marked, "ABc")
    }

    func testTheSwitchSendsWhatIsOpen() {
        let c = make()
        tapShift(c)
        english(c, "hel")
        tapShift(c)
        XCTAssertEqual(c.client.text, "hel")
        c.type("au/6wu0'")
        tapShift(c)
        XCTAssertEqual(c.client.text, "hel明天")
        XCTAssertEqual(c.client.marked, "")
    }

    func testDigitsMarksAndShortcutsAfterAWord() {
        let c = make()
        tapShift(c)
        english(c, "abc")
        XCTAssertTrue(press(c, Keys.code(for: "1"), "1"))
        XCTAssertEqual(c.client.text, "abc1")
        english(c, "hi")
        XCTAssertTrue(press(c, Keys.code(for: "1"), "!", flags: .shift))
        XCTAssertEqual(c.client.text, "abc1hi!")
        english(c, "hi")
        XCTAssertFalse(press(c, Keys.code(for: "s"), "s", flags: .command))
        XCTAssertEqual(c.client.text, "abc1hi!hi")
        english(c, "hi")
        XCTAssertFalse(press(c, left, "\u{F702}"))
        XCTAssertEqual(c.client.text, "abc1hi!hihi")
        XCTAssertFalse(press(c, Keys.code(for: "7"), "7"), "a digit opens no word")
    }

    /// Passwords, terminals, an app without a name, and the switch off: the letters are the app's.
    func testNoWordsWhereTheyAreNotWanted() {
        for bundle in ["com.apple.Terminal", "com.googlecode.iterm2", nil] {
            let c = make(bundle: bundle)
            tapShift(c)
            XCTAssertEqual(english(c, "ab"), [false, false])
            XCTAssertEqual(c.client.marked, "")
        }
        let c = make()
        tapShift(c)
        secure = true
        XCTAssertEqual(english(c, "ab"), [false, false])
        secure = false
        english(c, "ab")
        c.session.shell.setEnglishCandidates(false)
        XCTAssertEqual(c.client.text, "ab", "what is open is sent")
        XCTAssertEqual(english(c, "ab"), [false, false])
    }

    // MARK: settings

    func testTheSwitchGoesBackToCompleteZhuyinAndIsKept() {
        let store = MemoryMobileStore(mobile: nil)
        let c = make(store: store)
        let model = SettingsModel(shell: c.session.shell)
        XCTAssertTrue(model.mobile && model.englishCandidates)
        c.type("au/6wu0'")
        model.setMobile(false)
        XCTAssertEqual(c.client.text, "明天", "the composition is not lost")
        XCTAssertEqual(store.mobile, false)
        c.type("su3cl3")
        c.press(Keys.enter)
        XCTAssertEqual(c.client.text, "明天你好")
        model.setMobile(true)
        XCTAssertEqual(store.mobile, true)
        c.type("aw")
        XCTAssertTrue(c.panel.items.contains("明天"))
    }

    /// The scheme is sent to every engine, so a layout change keeps it.
    func testEveryEngineBuildReceivesTheScheme() {
        let c = make()
        let model = SettingsModel(shell: c.session.shell)
        model.selectLayout(.eten)
        model.selectLayout(.standard)
        c.type("aw")
        XCTAssertTrue(c.panel.items.contains("明天"))
    }

    func testTheVerticalListShowsReadings() {
        let c = make(vertical: true)
        c.type("aw")
        let i = c.panel.items.firstIndex(of: "明天")
        XCTAssertEqual(i.flatMap { c.panel.notes[$0] }, "ㄇㄧㄥˊ ㄊㄧㄢ")
    }

    // MARK: the user's words (§9)

    func testUserWordsAreReadWhenTheyChange() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("autokey-words-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: dir) }
        let file = UserWordsFile(url: dir.appendingPathComponent(UserWordsFile.name))
        let c = make(words: file)
        c.type("aw")
        XCTAssertFalse(c.panel.items.contains("冥添"))
        c.press(Keys.space)
        XCTAssertTrue(file.createIfMissing())
        XCTAssertEqual(file.read(), UserWordsFile.template)
        c.type("aw")
        XCTAssertFalse(c.panel.items.contains("冥添"), "the template adds nothing")
        c.press(Keys.space)
        try Data("冥添\tㄇㄧㄥˊ ㄊㄧㄢ\n".utf8).write(to: file.url)
        XCTAssertTrue(file.createIfMissing())
        XCTAssertEqual(file.read(), "冥添\tㄇㄧㄥˊ ㄊㄧㄢ\n", "an existing file is left as it is")
        c.type("aw")
        XCTAssertEqual(c.panel.items.first, "冥添")
        c.press(Keys.space)
        try FileManager.default.removeItem(at: file.url)
        c.type("aw")
        XCTAssertFalse(c.panel.items.contains("冥添"))
    }

    func testUserWordsRefuseLinksAndLargeFiles() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("autokey-words-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let real = dir.appendingPathComponent("real"), file = UserWordsFile(url: dir.appendingPathComponent(UserWordsFile.name))
        try Data("a".utf8).write(to: real)
        try FileManager.default.createSymbolicLink(at: file.url, withDestinationURL: real)
        XCTAssertNil(file.read())
        XCTAssertFalse(file.createIfMissing(), "a link is not written through")
        try FileManager.default.removeItem(at: file.url)
        try Data(repeating: 0x61, count: UserWordsFile.maxBytes).write(to: file.url)
        XCTAssertNotNil(file.read())
        try Data(repeating: 0x61, count: UserWordsFile.maxBytes + 1).write(to: file.url)
        XCTAssertNil(file.read())
        try Data([0xFF, 0xFE]).write(to: file.url)
        XCTAssertNil(file.read())
    }
}
