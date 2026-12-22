import Combine
import Foundation

/// Where the update setting and the last check live: the app's UserDefaults domain, memory in the tests.
@MainActor
public protocol UpdateStore: AnyObject {
    /// 自動檢查更新, key `updateAutoCheck`; absent means on.
    var autoCheck: Bool? { get set }
    /// When the last check was started, key `updateLastCheck`.
    var lastCheck: Date? { get set }
}

@MainActor
public final class MemoryUpdateStore: UpdateStore {
    public var autoCheck: Bool?
    public var lastCheck: Date?
    public init() {}
}

/// When autokey 更新.app runs (docs/spec/macos-autokey.md §2). The input method never connects to anything: once a day it launches that
/// program, which looks for a newer version, and it is not told what came of it.
@MainActor
public final class Updates: ObservableObject {
    public nonisolated static let interval: TimeInterval = 24 * 60 * 60

    /// `CFBundleShortVersionString`; `0.0.0` (a build without a tag) and a missing value read 開發版.
    public nonisolated static func versionText(_ version: String?) -> String {
        guard let version, !version.isEmpty, version != "0.0.0" else { return "開發版" }
        return version
    }

    /// Only with 自動檢查更新 on, and only when no check started in the last day. A last check in the future (the clock was set back) does not
    /// hold checks off until the clock catches up.
    public nonisolated static func shouldCheck(enabled: Bool, lastCheck: Date?, now: Date) -> Bool {
        guard enabled else { return false }
        guard let lastCheck else { return true }
        let elapsed = now.timeIntervalSince(lastCheck)
        return elapsed >= interval || elapsed < 0
    }

    public enum Launch: Equatable, Sendable {
        /// Says nothing unless there is a newer version.
        case daily
        /// 立即檢查: shows its answer.
        case asked
    }

    @Published public private(set) var autoCheck: Bool
    @Published public private(set) var lastCheck: Date?
    /// Opens autokey 更新.app.
    public var launch: (Launch) -> Void = { _ in }
    /// Closes the settings window, which floats above the windows of other programs, then goes on.
    public var closeSettings: (@escaping @MainActor () -> Void) -> Void = { $0() }

    private let store: UpdateStore

    public init(store: UpdateStore) {
        self.store = store
        autoCheck = store.autoCheck ?? true
        lastCheck = store.lastCheck
    }

    public func setAutoCheck(_ on: Bool) {
        autoCheck = on
        store.autoCheck = on
    }

    /// Called by the app's timer.
    public func tick(now: Date = Date()) {
        guard Self.shouldCheck(enabled: autoCheck, lastCheck: lastCheck, now: now) else { return }
        record(now)
        launch(.daily)
    }

    /// 立即檢查, whatever 自動檢查更新 says.
    public func checkNow(now: Date = Date()) {
        record(now)
        closeSettings { [weak self] in self?.launch(.asked) }
    }

    private func record(_ now: Date) {
        lastCheck = now
        store.lastCheck = now
    }
}
