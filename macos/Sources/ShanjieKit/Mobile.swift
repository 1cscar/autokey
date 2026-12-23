import AppKit
import Carbon.HIToolbox
import CShanjie

// Key scheme 3, the phone's way of typing (docs/spec/mobile-scheme.md): what the shell adds to the core's key table. The core decides every
// candidate and every state; the shell decides which keys reach it.

/// Where 手機式輸入 and 英文候選字 are kept; `nil` means never chosen, which is on.
@MainActor
public protocol MobileStore: AnyObject {
    var mobile: Bool? { get set }
    var englishCandidates: Bool? { get set }
}

/// In-memory. Its default is the complete-Zhuyin habit (key scheme 0), so a test asks for the phone's habit by name.
@MainActor
public final class MemoryMobileStore: MobileStore {
    public var mobile: Bool?
    public var englishCandidates: Bool?
    public init(mobile: Bool? = false, englishCandidates: Bool? = nil) {
        self.mobile = mobile
        self.englishCandidates = englishCandidates
    }
}

/// The user's own words (docs/spec/mobile-scheme.md §9): one file in the container, read again only when it changed. Its text is never logged.
public struct UserWordsFile: Sendable {
    public static let name = "user-words.tsv"
    public static let maxBytes = 64 * 1024
    /// What a new file holds: how to write a line.
    public static let template = """
    # autokey 自訂詞：每行一個詞，詞與注音之間按一次 Tab，每個字的注音用空格隔開。
    # 存檔後，下次開始打字就會生效。以 # 開頭的行不算。
    # 範例（刪掉行首的 # 就會生效）：
    #自動鍵\tㄗˋ ㄉㄨㄥˋ ㄐㄧㄢˋ

    """
    public let url: URL
    public init(url: URL) { self.url = url }

    public struct Stamp: Equatable, Sendable {
        let seconds: Int, nanoseconds: Int, size: Int64, inode: UInt64
    }

    /// `nil`: there is no regular file of this user there (a link is not followed).
    public func stamp() -> Stamp? {
        url.withUnsafeFileSystemRepresentation { path -> Stamp? in
            var st = stat()
            guard let path, lstat(path, &st) == 0, Self.usable(st) else { return nil }
            return Stamp(seconds: st.st_mtimespec.tv_sec, nanoseconds: st.st_mtimespec.tv_nsec, size: st.st_size, inode: st.st_ino)
        }
    }

    private static func usable(_ st: stat) -> Bool { st.st_mode & S_IFMT == S_IFREG && st.st_uid == geteuid() }

    /// `nil` for a link, another owner, more than 64 KiB, a NUL or text that is not UTF-8.
    public func read() -> String? {
        let fd = url.withUnsafeFileSystemRepresentation { $0.map { open($0, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC) } ?? -1 }
        guard fd >= 0 else { return nil }
        let file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        var st = stat()
        guard fstat(fd, &st) == 0, Self.usable(st), let data = try? file.read(upToCount: Self.maxBytes + 1) else { return nil }
        guard data.count <= Self.maxBytes, !data.contains(0) else { return nil }
        return String(data: data, encoding: .utf8)
    }

    /// Makes the file (0600, with the template) and its folder when there is none; an existing file is left as it is.
    public func createIfMissing() -> Bool {
        if stamp() != nil { return true }
        try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true,
                                                 attributes: [.posixPermissions: 0o700])
        let fd = url.withUnsafeFileSystemRepresentation { $0.map { open($0, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0o600) } ?? -1 }
        guard fd >= 0 else { return false }
        let file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        return (try? file.write(contentsOf: Data(Self.template.utf8))) != nil
    }
}

extension Shell {
    /// The words' folder, beside the learning folder so that 清除選字記憶 never touches it. In the container when sandboxed. Nothing is created here.
    public static func userWordsFile() -> UserWordsFile? {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first.map {
            UserWordsFile(url: $0.appendingPathComponent("autokey-words", isDirectory: true).appendingPathComponent(UserWordsFile.name))
        }
    }

    /// Whether the keys follow the phone's table: Double Pinyin keeps key scheme 0's (docs/spec/mobile-scheme.md §1).
    var mobileKeys: Bool { mobileOn && mode != .flypy }
    /// 可省略韻母 and the row are parts of the phone's habit; the two switches keep their values for the other one.
    var effectiveAbbreviation: Bool { mobileOn || abbreviationOn }
    var effectivePrediction: Bool { mobileOn || predictionOn }

    /// Sends the words when a composition is about to start and the file or the engine is not the one sent last.
    func syncUserWords(_ engine: CoreEngine) {
        guard mobileKeys, let file = userWords else { return }
        let stamp = file.stamp()
        if let last = userWordsSent, last.engine == ObjectIdentifier(engine), last.stamp == stamp { return }
        userWordsSent = (ObjectIdentifier(engine), stamp)
        if engine.setUserWords(stamp.flatMap { _ in file.read() }) != 0 { _ = engine.setUserWords(nil) }
    }

    /// 手機式輸入: what is composed goes to the app first, then the engine gets the habit and the two switches that come with it.
    func setMobile(_ on: Bool) {
        guard on != mobileOn else { return }
        if composing { owner?.finish(mode: 0) }
        mobileOn = on
        mobileStore.mobile = on
        if let engine {
            dropOnFailure(engine.setKeyScheme(mobileScheme))
            dropOnFailure(engine.setPrediction(effectivePrediction))
            dropOnFailure(engine.setAbbreviation(effectiveAbbreviation))
        }
        hideCandidates()
        changed()
    }

    var mobileScheme: UInt32 { mobileOn ? 3 : 0 }

    /// 英文候選字: a word that is open goes to the app as typed.
    func setEnglishCandidates(_ on: Bool) {
        guard on != englishCandidatesOn else { return }
        if !on, engineAscii, composing { owner?.finish(mode: 0) }
        englishCandidatesOn = on
        mobileStore.englishCandidates = on
        changed()
    }
}

extension Session {
    /// The letter this event types, in lower case, with whether it is a capital: what the keyboard and Caps Lock made of it, as in any other app.
    /// `caps`: the light means English and not capitals (`Shell.capsEnglish`), so only Shift makes one.
    static func englishLetter(_ event: NSEvent, caps: Bool = false) -> (ch: UInt32, capital: Bool)? {
        guard event.modifierFlags.isDisjoint(with: [.control, .option, .command]), KeyMap.keypadChars[event.keyCode] == nil,
              let s = event.characters, s.unicodeScalars.count == 1, let c = s.unicodeScalars.first else { return nil }
        switch c.value {
        case 0x61...0x7A: return (c.value, caps && event.modifierFlags.contains(.shift))
        case 0x41...0x5A: return (c.value + 0x20, !caps || event.modifierFlags.contains(.shift))
        default: return nil
        }
    }

    /// The keys of key scheme 3; `nil`: the key is handled as under the other habits.
    func mobileHandle(_ event: NSEvent) -> Bool? {
        guard shell.mobileOn else { return nil }
        // docs/spec/mobile-scheme.md §4: the repeats of the Space that ended a composition would type spaces after the text.
        let space = Int(event.keyCode) == kVK_Space
        if space, event.isARepeat, shell.spaceHeld { return true }
        shell.spaceHeld = space && shell.composing
        return shell.engineAscii ? englishHandle(event) : shell.mobileKeys ? zhuyinHandle(event) : nil
    }

    /// docs/spec/mobile-scheme.md §11. The English state: a letter opens a word where words are wanted, and every key belongs to an open one.
    private func englishHandle(_ event: NSEvent) -> Bool? {
        let letter = Self.englishLetter(event, caps: shell.capsEnglish).map {
            ShanjieKey(kind: KeyMap.char, ch: $0.ch, modifiers: ($0.capital ? KeyMap.modifiers(.shift) : 0) | KeyMap.english)
        }
        guard shell.composing else {
            guard let letter, shell.englishCandidatesOn, !shell.isSecureInput() else { return nil }
            guard let bundle = client.bundleIdentifier, !bundle.isEmpty, !LeftContext.terminals.contains(bundle) else { return nil }
            return send(letter)
        }
        if let letter { return send(letter) }
        // A shortcut, or a key the core does not know: the word goes in as typed and the key does what it does in the app.
        guard event.modifierFlags.isDisjoint(with: [.control, .option, .command]), let key = mobileKey(event) else {
            finish(mode: 0)
            return false
        }
        return send(key)
    }

    /// docs/spec/mobile-scheme.md §4 on a Mac keyboard: Control shortcuts stay the app's unless 用 Ctrl 打全形標點 is on, Caps Lock types as macOS has it
    /// with nothing composed, and an Option character does not replace the composition.
    private func zhuyinHandle(_ event: NSEvent) -> Bool? {
        let flags = event.modifierFlags
        if flags.contains(.control), !flags.contains(.command), !shell.ctrlPunctOn {
            if !shell.composing { forgetSpacing() }
            return false
        }
        guard shell.composing else { return nil }
        if flags.contains(.option), flags.isDisjoint(with: [.control, .command]), KeyMap.ansi[event.keyCode] != nil { return true }
        guard let key = mobileKey(event) else { return nil }
        // No wait for a rerank here: what Space sends is what the row shows, never a sentence that came in between.
        return send(key)
    }

    /// The table's key with Caps Lock taken out, and the page keys, which the core knows in every state of this scheme.
    private func mobileKey(_ event: NSEvent) -> ShanjieKey? {
        let flags = event.modifierFlags.subtracting(.capsLock)
        if let kind = KeyMap.pageKeys[event.keyCode] { return ShanjieKey(kind: kind, ch: 0, modifiers: KeyMap.modifiers(flags)) }
        return KeyMap.translate(keyCode: event.keyCode, flags: flags)
    }
}
