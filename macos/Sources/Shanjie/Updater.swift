import AppKit
import os
import ShanjieKit

/// The update setting and the last check, keys `updateAutoCheck` and `updateLastCheck`.
@MainActor
final class DefaultsUpdateStore: UpdateStore {
    var autoCheck: Bool? {
        get { UserDefaults.standard.object(forKey: "updateAutoCheck") as? Bool }
        set { UserDefaults.standard.set(newValue, forKey: "updateAutoCheck") }
    }
    var lastCheck: Date? {
        get { UserDefaults.standard.object(forKey: "updateLastCheck") as? Date }
        set { UserDefaults.standard.set(newValue, forKey: "updateLastCheck") }
    }
}

/// Opens autokey 更新.app when `Updates` says so (docs/spec/macos-autokey.md §2). Nothing in this process connects: the sandbox would refuse it.
@MainActor
final class Updater {
    private nonisolated static let log = Logger(subsystem: "io.github.1cscar.inputmethod.autokey", category: "update")
    /// A minute after the start, so it does not compete with loading the models; then hourly, which only bounds how late a due check runs.
    private static let firstTick: TimeInterval = 60
    private static let tickEvery: TimeInterval = 60 * 60
    private var timer: Timer?

    /// `nil` when this bundle has no feed: a copy somebody built.
    static func updates() -> Updates? {
        Bundle.main.object(forInfoDictionaryKey: "SUFeedURL") is String ? Updates(store: DefaultsUpdateStore()) : nil
    }

    init(updates: Updates) {
        updates.launch = { Self.open($0) }
        let t = Timer(timeInterval: Self.tickEvery, repeats: true) { _ in MainActor.assumeIsolated { updates.tick() } }
        t.fireDate = Date(timeIntervalSinceNow: Self.firstTick)
        RunLoop.main.add(t, forMode: .common)
        timer = t
    }

    private static func open(_ launch: Updates.Launch) {
        let helper = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/autokey 更新.app")
        let c = NSWorkspace.OpenConfiguration()
        c.addsToRecentItems = false
        c.promptsUserIfNeeded = false
        c.activates = launch == .asked
        let done: @Sendable (NSRunningApplication?, (any Error)?) -> Void = { _, error in
            if error != nil { log.error("the updater did not open") }
        }
        switch launch {
        case .daily: NSWorkspace.shared.openApplication(at: helper, configuration: c, completionHandler: done)
        // A sandboxed program's launch arguments are dropped, so being given a document is what says that a person asked.
        case .asked: NSWorkspace.shared.open([Bundle.main.bundleURL.appendingPathComponent("Contents/Info.plist")], withApplicationAt: helper, configuration: c, completionHandler: done)
        }
    }
}
