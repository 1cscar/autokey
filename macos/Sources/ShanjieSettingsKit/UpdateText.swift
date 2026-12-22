import Foundation

/// The 關於 page's text about updates (docs/spec/macos-autokey.md §2).
public enum UpdateText {
    public static let toggle = "自動檢查更新"
    public static let checkNow = "立即檢查"
    public static let never = "還沒檢查過"
    public static let note = "每天最多一次，由「autokey 更新」到 GitHub 看有沒有新版本；有的話會先問你，按下才更新。輸入法本身不連網，輸入內容、選字記憶與設定都只存在這台 Mac。"
    /// A copy somebody built, which nothing published replaces.
    public static let localBuild = "這份是自行建置的，不會檢查更新。輸入內容、選字記憶與設定都只存在這台 Mac。"
}
