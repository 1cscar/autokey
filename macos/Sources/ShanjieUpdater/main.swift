import AppKit
import os
import Sparkle
import UpdateHost

/// autokey 更新.app (docs/spec/macos-autokey.md §2): at `<input method>.app/Contents/Helpers`, not sandboxed, and the only program of autokey
/// that connects to anything. It updates the one bundle that contains it, and only when that bundle is installed in an Input Methods folder.
/// The feed and the key come from that bundle's Info.plist; this one has none.
///
/// Launched by the input method once a day, it says nothing unless there is a newer version, and then waits until nobody is typing. Launched
/// with a document (what it is does not matter), it was asked for by 立即檢查 and answers at once. It logs static strings only.
final class Helper: NSObject, NSApplicationDelegate, SPUUpdaterDelegate {
    static let log = Logger(subsystem: "io.github.1cscar.inputmethod.autokey", category: "updater")

    private let host: Bundle
    private let feed: String
    private var updater: SPUUpdater?
    /// 立即檢查: the answer is shown whatever it is.
    private var asked = false
    private var showing = false
    private var found = false
    private var waiting: Timer?

    init(host: Bundle, feed: String) {
        self.host = host
        self.feed = feed
    }

    func applicationDidFinishLaunching(_ note: Notification) {
        let driver = SPUStandardUserDriver(hostBundle: host, delegate: nil)
        let u = SPUUpdater(hostBundle: host, applicationBundle: host, userDriver: driver, delegate: self)
        do { try u.start() } catch {
            Self.log.error("the updater did not start")
            NSApp.terminate(nil)
            return
        }
        updater = u
        if asked { show() } else { u.checkForUpdateInformation() }
    }

    /// Before `applicationDidFinishLaunching` on a launch with a document, later while a daily check waits.
    func application(_ application: NSApplication, open urls: [URL]) {
        asked = true
        if updater != nil { show() }
    }

    /// Sparkle's own window: the notes, the download, the check of the signature, the replacement.
    private func show() {
        waiting?.invalidate()
        waiting = nil
        guard let updater, !showing else { return }
        // The silent check still runs: its end comes back here (`didFinishUpdateCycleFor`).
        guard !updater.sessionInProgress else { return }
        showing = true
        NSApp.setActivationPolicy(.regular)
        NSApp.activate(ignoringOtherApps: true)
        updater.checkForUpdates()
        // Above other apps' windows until it is answered: with Stage Manager on, a normal window leaves for the edge of the screen as soon as
        // another app is used, and is easily missed. Sparkle opens several windows, one after another.
        let t = Timer(timeInterval: 0.25, repeats: true) { _ in
            for w in NSApp.windows where w.isVisible && w.level == .normal { w.level = .floating }
        }
        RunLoop.main.add(t, forMode: .common)
    }

    private func showWhenQuiet() {
        let began = Date()
        let t = Timer(timeInterval: 1, repeats: true) { [weak self] _ in
            // ~0: any kind of event.
            let idle = CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: CGEventType(rawValue: ~0)!)
            switch UpdateHost.wait(idle: idle, waited: Date().timeIntervalSince(began)) {
            case .show: self?.show()
            case .wait: break
            case .giveUp: NSApp.terminate(nil)
            }
        }
        RunLoop.main.add(t, forMode: .common)
        waiting = t
    }

    // MARK: SPUUpdaterDelegate

    /// The host's Info.plist value: Sparkle would read the user defaults first.
    func feedURLString(for updater: SPUUpdater) -> String? { feed }

    /// Sparkle's own schedule is not used.
    func updater(_ updater: SPUUpdater, mayPerform updateCheck: SPUUpdateCheck) throws {
        guard updateCheck != .updatesInBackground else {
            throw NSError(domain: "AutokeyUpdater", code: 2, userInfo: [NSLocalizedDescriptionKey: "background checks are off"])
        }
    }

    func updater(_ updater: SPUUpdater, shouldProceedWithUpdate item: SUAppcastItem, updateCheck: SPUUpdateCheck) throws {
        guard UpdateHost.allowsInstall(type: item.installationType) else {
            throw NSError(domain: "AutokeyUpdater", code: 1, userInfo: [NSLocalizedDescriptionKey: "unsupported update type"])
        }
    }

    func updater(_ updater: SPUUpdater, didFindValidUpdate item: SUAppcastItem) { found = true }

    func updater(_ updater: SPUUpdater, didFinishUpdateCycleFor updateCheck: SPUUpdateCheck, error: (any Error)?) {
        if updateCheck == .updatesInBackground { return }
        let newer = found && error == nil
        found = false
        // One turn later Sparkle's session has ended.
        DispatchQueue.main.async { [self] in
            if updateCheck == .updateInformation, asked { return show() }
            if updateCheck == .updateInformation, newer { return showWhenQuiet() }
            if !updater.sessionInProgress { NSApp.terminate(nil) }
        }
    }
}

private func exitQuietly(_ why: StaticString) -> Never {
    Helper.log.error("\(String(describing: why), privacy: .public)")
    exit(1)
}

let home = getpwuid(getuid()).map { String(cString: $0.pointee.pw_dir) } ?? ""
guard !home.isEmpty, let hostURL = UpdateHost.host(helper: Bundle.main.bundleURL, roots: UpdateHost.roots(home: home)),
      let host = Bundle(url: hostURL)
else { exitQuietly("not inside an installed input method") }
guard let feed = UpdateHost.feedURL(info: host.infoDictionary) else { exitQuietly("this build does not update") }

let app = NSApplication.shared
let helper = Helper(host: host, feed: feed)
app.delegate = helper
app.run()
