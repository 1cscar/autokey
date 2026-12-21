import Foundation

/// Which installed input method bundle a program inside it belongs to (docs/spec/install-and-update.md §6.3). Foundation only.
public enum UpdateHost {
    /// The folder names scripts/build-app.sh gives the shipping and the development ID.
    public static let appNames = ["autokey.app", "autokey-dev.app"]

    /// The two places an input method bundle may be installed: the system's and the user's Input Methods folder. The home
    /// (`pw_dir`) is resolved with realpath first, so a home given through a symlink, with other letter case or a trailing
    /// slash still matches the real path `host` compares with; a home that does not exist is used as given, minus trailing
    /// slashes.
    public static func roots(home: String) -> [String] {
        var h = home
        if let real = realpath(home, nil) {
            h = String(cString: real)
            free(real)
        }
        while h.count > 1, h.hasSuffix("/") { h.removeLast() }
        return ["/Library/Input Methods", h + "/Library/Input Methods"]
    }

    /// The host: the bundle three levels above the helper (`<host>/Contents/Helpers/<helper>`), only when its real path
    /// is exactly `<root>/<one of appNames>`. Any other place (a copy in a container or on the Desktop, a symlink that leads
    /// elsewhere) gives `nil`, and the helper exits without a window. The caller supplies nothing: not an argument, not a path.
    public static func host(helper: URL, roots: [String]) -> URL? {
        let up = helper.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        guard let real = realpath(up.path, nil) else { return nil }
        defer { free(real) }
        let path = String(cString: real)
        guard roots.contains(where: { r in appNames.contains { path == r + "/" + $0 } }) else { return nil }
        return URL(fileURLWithPath: path)
    }
}
