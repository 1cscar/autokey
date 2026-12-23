import AppKit
import ShanjieSettingsKit
import SwiftUI

// The settings window's pages (docs/spec/macos-shell.md §9). Every value comes from the input method's snapshot through `SettingsModel`; every
// control sends a command and takes effect at once. Strings that came over the pipe are shown with `Text(verbatim:)`.

/// The input method's bundle, three levels up from this program's (`Contents/Helpers/autokey 設定.app`), read only: the inherited
/// sandbox can read it (step 0). Only its icon is read.
enum HostBundle {
    static let url = Bundle.main.bundleURL.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    static let icon: NSImage = NSImage(contentsOf: url.appendingPathComponent("Contents/Resources/AppIcon.icns"))
        ?? NSWorkspace.shared.icon(for: .applicationBundle)
}

/// The sidebar pages' titles and symbols (docs/spec/macos-shell.md §9.2); the pages themselves are `SettingsPage` (ShanjieSettingsKit).
extension SettingsPage {
    var title: String {
        switch self {
        case .status: "狀態"
        case .general: "一般"
        case .candidates: "選字"
        case .appearance: "外觀"
        case .memory: "選字記憶"
        case .about: "關於"
        }
    }

    var symbol: String {
        switch self {
        case .status: "checkmark"
        case .general: "gearshape.fill"
        case .candidates: "character.cursor.ibeam"
        case .appearance: "paintpalette.fill"
        case .memory: "clock.arrow.circlepath"
        case .about: "info"
        }
    }

    var tint: Color {
        switch self {
        case .status: .green
        case .general: .gray
        case .candidates: .blue
        case .appearance: .purple
        case .memory: .orange
        case .about: .gray
        }
    }
}

final class SettingsNavigation: ObservableObject {
    @Published var page: SettingsPage = .status
}

/// The window's content (docs/spec/macos-shell.md §9.2), laid out like System Settings: the pages in the system's sidebar, the selected page's
/// form beside it, its name in the title bar. The selection is view state in the window's one hosting view.
struct SettingsForm: View {
    static let sidebarWidth: CGFloat = 200
    static var width: CGFloat { sidebarWidth + SettingsPageForm.formWidth }
    @ObservedObject var model: SettingsModel
    let appLabels: AppLabels
    @ObservedObject var navigation: SettingsNavigation

    var body: some View {
        NavigationSplitView(columnVisibility: .constant(.all)) {
            // A click on the sidebar's empty space or a ⌘-click deselects; keep the page instead of showing none.
            List(SettingsPage.allCases, id: \.self, selection: Binding(get: { navigation.page }, set: { if let p = $0 { navigation.page = p } })) { p in
                Label { Text(p.title) } icon: { SidebarTile(symbol: p.symbol, tint: p.tint) }
            }
            .navigationSplitViewColumnWidth(Self.sidebarWidth)
            .toolbar(removing: .sidebarToggle)
        } detail: {
            // A fresh form per page, so a page opens at its top rather than at the previous page's scroll offset.
            SettingsPageForm(page: navigation.page, model: model, appLabels: appLabels)
                .id(navigation.page)
                .navigationTitle(navigation.page.title)
        }
    }
}

/// A sidebar icon as System Settings draws it: a white symbol on a coloured rounded square.
private struct SidebarTile: View {
    let symbol: String
    let tint: Color

    var body: some View {
        Image(systemName: symbol)
            .font(.system(size: 11, weight: .semibold))
            .foregroundStyle(.white)
            .frame(width: 20, height: 20)
            .background(tint.gradient, in: RoundedRectangle(cornerRadius: 5, style: .continuous))
            .accessibilityHidden(true)
    }
}

/// A key as it is printed on the keyboard, for the 狀態 page's table.
private struct KeyCap: View {
    let name: String

    var body: some View {
        Text(name)
            .font(.callout)
            .padding(.horizontal, 7)
            .padding(.vertical, 2)
            .background(.quaternary, in: RoundedRectangle(cornerRadius: 5, style: .continuous))
    }
}

/// A toggle or picker with its line of explanation under the title, as System Settings has it.
private struct Titled: View {
    let title: String
    let note: String
    init(_ title: String, _ note: String) { self.title = title; self.note = note }

    var body: some View {
        Text(title)
        Text(note).foregroundStyle(.secondary)
    }
}

/// One page's controls, system controls only; each control writes through `SettingsModel`. The sections are the single
/// form's (docs/spec/macos-shell.md §9.3), grouped by page.
struct SettingsPageForm: View {
    /// Chosen to fit the controls and their labels on one line each; not measured against any reference.
    static let formWidth: CGFloat = 500
    /// Icon-to-slider gap, Syrtis's value (TokenBar GlassTintControl.swift `HStack(spacing: 8)`); not measured.
    private static let tintIconSpacing: CGFloat = 8
    /// The app icons in the 個別設定的 App list: one line of body text; not measured against any reference.
    private static let appIconSize: CGFloat = 16
    /// The load-mode row (docs/spec/c-abi.md §5.6; the same wording on Windows and Linux). The measured memory and latency of both modes are
    /// added to the popover per machine once measured; until then it says what the switch does, not that it is faster or smaller.
    static let speedFirstTitle = "速度優先"
    static let speedFirstInfo = "開啟後，詞庫與模型檔在輸入法執行期間留在記憶體裡；關閉時用到才讀取。切換後輸入法會重新載入。"
    /// The ⓘ popover's text width: about 24 CJK characters of body text a line; not measured against any reference.
    private static let infoPopoverWidth: CGFloat = 300
    /// The four pair checkboxes, in the order of the bits of `shanjie_engine_set_fuzzy` (docs/spec/decoder.md §6.2).
    private static let fuzzyPairs = ["ㄣ／ㄥ", "ㄓ／ㄗ", "ㄔ／ㄘ", "ㄕ／ㄙ"]
    /// Chosen by eye to arrange the 27 symbol checkboxes in two columns inside `formWidth`; not measured against any reference.
    private static let halfPunctColumnCount = 2
    /// Chosen by eye for the vertical gap between the three symbol groups and the reset button inside the disclosure group; not measured against any reference.
    private static let halfPunctGroupSpacing: CGFloat = 10
    /// Chosen by eye for the gap between a group's caption heading and its checkbox grid; not measured against any reference.
    private static let halfPunctHeaderSpacing: CGFloat = 4
    /// Chosen by eye for the row spacing inside the 2-column checkbox grid; not measured against any reference.
    private static let halfPunctRowSpacing: CGFloat = 6
    /// Chosen by eye for the top inset below the DisclosureGroup header row; not measured against any reference.
    private static let halfPunctTopPadding: CGFloat = 4
    let page: SettingsPage
    @ObservedObject var model: SettingsModel
    let appLabels: AppLabels
    /// The try fields' text; not saved.
    @State private var tryText = ""

    private func bind<T>(_ value: T, _ set: @escaping (T) -> Void) -> Binding<T> { Binding(get: { value }, set: set) }

    var body: some View {
        Form {
            switch page {
            case .status: status
            case .general: general
            case .candidates: candidates
            case .appearance: appearance
            case .memory: memory
            case .about: AboutSections(model: model)
            }
        }
        .formStyle(.grouped)
        .frame(minWidth: Self.formWidth)
        // docs/spec/macos-shell.md §13.3: the whole text first; only 複製 puts it, unchanged, on the pasteboard.
        .sheet(isPresented: Binding(get: { model.diagPreview != nil }, set: { if !$0 { model.closeDiagPreview() } })) {
            VStack(alignment: .leading) {
                ScrollView {
                    Text(verbatim: model.diagPreview ?? "").font(.system(.caption, design: .monospaced))  // not selectable: ⌘C would skip the copy below
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .frame(width: Self.diagPreviewSize.width, height: Self.diagPreviewSize.height)
                HStack {
                    Spacer()
                    Button("取消", role: .cancel) { model.closeDiagPreview() }.keyboardShortcut(.cancelAction)
                    Button("複製") { model.copyDiagPreview() }
                    .keyboardShortcut(.defaultAction)
                }
            }
            .padding()
        }
    }

    // MARK: 狀態

    private static let layouts: [(InputMode, String)] = [(.standard, "注音（標準）"), (.eten, "注音（倚天）"), (.pinyin, "漢語拼音"), (.flypy, "雙拼")]

    private var keyTable: [(String, String)] {
        if model.layout == .flypy || !model.mobile {
            return [("空白鍵", "一聲或選字"), ("↓", "開啟候選字"), ("Enter", "送出")]
        }
        let first = model.layout == .pinyin ? [] : [(model.layout == .eten ? "5" : "'", "一聲")]
        return [("空白鍵", "送出第一個候選字"), ("Tab 或 →", "往右選下一個"), ("1–9", "選字中直接選該編號"), ("↓", "展開更多候選字")] + first
            + (model.shiftToggle ? [("Shift", "單按切換中文與英文")] : [])
    }

    @ViewBuilder private var status: some View {
        Section {
            HStack(spacing: 12) {
                Image(nsImage: HostBundle.icon).resizable().frame(width: 52, height: 52).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: model.snapshot.displayName).font(.title2.weight(.semibold))
                    Text(verbatim: model.snapshot.versionText).foregroundStyle(.secondary)
                }
            }
            .padding(.vertical, 2)
        }
        Section {
            LabeledContent(MenuText.inputHabit, value: model.mobile && model.layout != .flypy ? MenuText.mobile : MenuText.completeZhuyin)
            LabeledContent("鍵盤排列", value: Self.layouts.first { $0.0 == model.layout }?.1 ?? "")
            StatusRow(title: "詞庫", ok: model.engineReady, text: model.engineReady ? "可以使用" : "讀不到，請重新安裝")
            StatusRow(title: "語意校正模型", ok: model.modelReady, text: model.modelReady ? "可以使用" : "讀不到，仍可打字")
            StatusRow(title: "選字記憶", ok: !model.unavailable && !model.pausedSecure,
                      text: model.unavailable ? "無法存檔" : model.pausedSecure ? "已暫停（安全輸入）" : "可以使用")
        }
        Section("怎麼打") {
            ForEach(keyTable, id: \.0) { key, what in
                LabeledContent { KeyCap(name: key) } label: { Text(what) }
            }
            // A plain system text field the input method composes into: typing here is typing with autokey itself.
            TextField("試打", text: $tryText, prompt: Text(model.mobile && model.layout == .standard ? "例如 ㄇㄊ 再按空白鍵" : "在這裡試打"))
        }
        Section("診斷") {
            Toggle(isOn: bind(model.diagLog, model.setDiagLog)) {
                Titled("記錄偶發問題的診斷資料", "只留在這台 Mac 的記憶體裡，不會自動送出，輸入法結束就消失。不記你打的字。")
            }
            DisclosureGroup("記了什麼") {
                Text("放開 Shift 時算不算單按（按著 Shift 打字時不記）、切換中英、換 App 的時間與 App 的識別碼（例如 com.apple.TextEdit），以及每段期間 Shift 等修飾鍵是否都送到了輸入法（只記全部、部分或沒有）。安全輸入時不記 Shift 與修飾鍵；切換中英照記。")
                    .font(.callout).foregroundStyle(.secondary)
            }
            Button("複製診斷紀錄…") { model.openDiagPreview() }
                .disabled(model.diagLogEmpty)
        }
    }

    // MARK: 一般

    @ViewBuilder private var general: some View {
        Section("鍵盤") {
            Picker(selection: bind(model.mobile, model.setMobile)) {
                Text(MenuText.mobile).tag(true)
                Text(MenuText.completeZhuyin).tag(false)
            } label: {
                Titled(MenuText.inputHabit, model.mobile ? MenuText.mobileNote : MenuText.completeNote)
            }
            Picker("鍵盤排列", selection: bind(model.layout, model.selectLayout)) {
                ForEach(Self.layouts, id: \.0) { Text($0.1).tag($0.0) }
            }
                    // docs/spec/macos-shell.md §9.3: only for 雙拼. 自訂 is listed while a loadable file is stored; its basename is shown under the picker.
                    if model.showsShuangpinScheme {
                        Picker(MenuText.shuangpinScheme, selection: Binding(get: { model.shuangpinScheme }, set: { model.selectShuangpinScheme($0) })) {
                            Text(MenuText.shuangpinMicrosoft).tag(ShuangpinScheme.microsoft)
                            Text(MenuText.shuangpinGB).tag(ShuangpinScheme.gb)
                            if model.hasCustomShuangpin {
                                Text(MenuText.shuangpinCustom).tag(ShuangpinScheme.custom)
                            }
                        }
                        .disabled(model.shuangpinImportBusy)
                        if let name = model.shuangpinCustomName {
                            Text(verbatim: MenuText.shuangpinCustomFile(name))
                                .font(.caption).foregroundStyle(.secondary)
                        }
                        HStack {
                            Button(MenuText.shuangpinImport) { model.importShuangpin() }
                            Button(MenuText.shuangpinReset) { model.resetShuangpinScheme() }
                        }
                        .disabled(model.shuangpinImportBusy)
                        Text(MenuText.shuangpinNote)
                            .font(.caption).foregroundStyle(.secondary)
                        if let error = model.shuangpinError {
                            Text(verbatim: error).font(.caption).foregroundStyle(.red)
                        }
                    }
        }
        Section("中文與英文") {
            Toggle(isOn: bind(model.shiftToggle, model.setShiftToggle)) {
                Titled(MenuText.shiftToggle, model.mobile ? MenuText.mobileShiftNote : MenuText.shiftToggleNote)
            }
            Picker(MenuText.shiftSide, selection: bind(model.shiftSide, model.setShiftSide)) {
                Text(MenuText.shiftSideBoth).tag(ShiftSide.both)
                Text(MenuText.shiftSideRight).tag(ShiftSide.right)
                Text(MenuText.shiftSideLeft).tag(ShiftSide.left)
            }
            .disabled(!model.shiftSideEnabled)
            if model.mobile && model.shiftToggle {
                LabeledContent {
                    Button(MenuText.openKeyboardSettings) {
                        NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.Keyboard-Settings.extension")!)
                    }
                } label: {
                    Titled(MenuText.capsLock, MenuText.capsLockNote)
                }
            }
            if model.mobile {
                Toggle(isOn: bind(model.englishCandidates, model.setEnglishCandidates)) {
                    Titled(MenuText.englishCandidates, MenuText.englishCandidatesNote)
                }
            }
            Text(MenuText.switchNote).font(.callout).foregroundStyle(.secondary)
        }
        Section("按鍵") {
            // docs/spec/keys-and-composition.md §4.1.4, docs/spec/mobile-scheme.md §4: what Space does on a composition; greyed in Double Pinyin and,
            // under complete Zhuyin, in Hanyu Pinyin.
            Picker(selection: bind(model.spaceBehavior, model.setSpaceBehavior)) {
                ForEach(SpaceBehavior.allCases, id: \.self) {
                    Text(model.mobile ? SettingsModel.mobileSpaceLabel($0) : SettingsModel.spaceBehaviorLabel($0)).tag($0)
                }
            } label: {
                Titled(SettingsModel.spaceBehaviorTitle, model.mobile ? SettingsModel.mobileSpaceNote : SettingsModel.spaceBehaviorNote)
            }
            .disabled(!model.spaceBehaviorEnabled)
            if !model.mobile {
                Toggle(isOn: bind(model.shiftEnterCommitOnly, model.setShiftEnterCommitOnly)) {
                    Titled("Shift + Enter 只確認組字", model.layout == .pinyin
                        ? "關閉時，按下會保留組字。開啟後，會把已選字和還沒轉換的拼音字母輸入到 App。組字區空白時，按鍵照常交給 App。"
                        : "關閉時，確認組字後，App 仍可能換行。開啟後，autokey 會攔下這次按鍵，讓你留在同一行繼續輸入。組字區空白時，按鍵照常交給 App。")
                }
            }
        }
        Section("標點") {
                    // docs/spec/keys-and-composition.md §8.1: a native Picker; the next key follows it.
                    Picker(MenuText.punctLayout, selection: Binding(get: { model.displayedPunctLayout }, set: { model.setPunctLayout($0) })) {
                        Text(MenuText.punctLayoutApple).tag(PunctLayout.apple)
                        Text(MenuText.punctLayoutMcbopomofo).tag(PunctLayout.mcbopomofo)
                        if model.punctLayoutSupportsPinyin {
                            Text(MenuText.punctLayoutPinyin).tag(PunctLayout.pinyin)
                        }
                    }
                    if let note = model.punctLayoutPreservedNote {
                        Text(note)
                            .font(.caption).foregroundStyle(.secondary)
                    }
            // docs/spec/keys-and-composition.md §4.1.1: the marks of Microsoft Bopomofo's Ctrl keys; every layout and habit.
            Toggle(isOn: bind(model.ctrlPunct, model.setCtrlPunct)) { Titled(SettingsModel.ctrlPunctTitle, SettingsModel.ctrlPunctNote) }
                    // docs/spec/keys-and-composition.md §8.1: native Toggle, caption note, and collapsed DisclosureGroup with 2-column checkboxes.
                    Toggle(MenuText.halfPunct, isOn: Binding(get: { model.halfPunct }, set: { model.setHalfPunct($0) }))
                    Text(MenuText.halfPunctNote)
                        .font(.caption).foregroundStyle(.secondary)
                    DisclosureGroup(MenuText.halfPunctCustomize) {
                        VStack(alignment: .leading, spacing: Self.halfPunctGroupSpacing) {
                            ForEach(HalfPunctCatalog.groups) { group in
                                VStack(alignment: .leading, spacing: Self.halfPunctHeaderSpacing) {
                                    Text(group.title)
                                        .font(.caption).foregroundStyle(.secondary)
                                    LazyVGrid(
                                        columns: Array(repeating: GridItem(.flexible(), alignment: .leading), count: Self.halfPunctColumnCount),
                                        alignment: .leading,
                                        spacing: Self.halfPunctRowSpacing
                                    ) {
                                        ForEach(group.items) { item in
                                            Toggle(
                                                item.label,
                                                isOn: Binding(
                                                    get: { (model.halfPunctMask >> UInt32(item.bit)) & 1 == 1 },
                                                    set: { model.setHalfPunct(bit: item.bit, $0) }
                                                )
                                            )
                                            .toggleStyle(.checkbox)
                                            .disabled(model.isHalfPunctBitDisabled(item.bit))
                                        }
                                    }
                                }
                            }
                            if let note = model.halfPunctLayoutNote {
                                Text(note)
                                    .font(.caption).foregroundStyle(.secondary)
                            }
                            Button(MenuText.halfPunctReset) {
                                model.resetHalfPunctMask()
                            }
                        }
                        .padding(.top, Self.halfPunctTopPadding)
                    }
                    .disabled(!model.halfPunct)
        }
                Section("聊天／書面") {
                    Picker("切換方式", selection: Binding(get: { model.profileMode }, set: { model.setProfileMode($0) })) {
                        Text("依 App 自動").tag(ProfileMode.auto)
                        Text("一律聊天").tag(ProfileMode.chat)
                        Text("一律書面").tag(ProfileMode.formal)
                    }
                    Text("依 App 自動：聊天 App（Discord、LINE、訊息等）用聊天設定，其他 App 用書面設定。")
                        .font(.caption).foregroundStyle(.secondary)
                    Text("個別設定的 App")
                    if model.appProfiles.isEmpty {
                        Text("在 App 裡打開 autokey 選單，勾選「\(MenuText.appChat)」，就會列在這裡。")
                            .font(.caption).foregroundStyle(.secondary)
                    } else {
                        ForEach(appLabels.sorted(model.appProfiles), id: \.row.bundle) { item in
                            HStack {
                                Image(nsImage: item.label.icon).resizable().frame(width: Self.appIconSize, height: Self.appIconSize)
                                    .accessibilityHidden(true)
                                Text(verbatim: item.label.name)
                                Spacer()
                                // Dimmed outside 依 App 自動, where the choice is kept but not used; removing stays possible.
                                Text(item.row.chat ? "聊天" : "書面")
                                    .foregroundStyle(model.profileMode == .auto ? .secondary : .tertiary)
                                Button { model.removeAppProfile(item.row.bundle) } label: { Image(systemName: "minus.circle") }
                                    .buttonStyle(.borderless)
                                    .accessibilityLabel("移除")
                            }
                        }
                    }
                }
        // docs/spec/c-abi.md §5.6.
        Section("效能") {
            Toggle(isOn: bind(model.speedFirst, model.setSpeedFirst)) { Titled(Self.speedFirstTitle, Self.speedFirstInfo) }
        }
    }

    // MARK: 選字

    @ViewBuilder private var candidates: some View {
        Section("排序") {
            // Greyed while 避免把敏感字詞排在前面 is off or the small model did not load, like the menu item: the core makes no rerank job then
            // (docs/spec/semantic-rerank.md §8.2, §8.3).
            Toggle(isOn: bind(model.rerank, model.setRerank)) { Titled(MenuText.rerank, "依前後文重新排序候選字，全部在這台 Mac 上計算。") }
                .disabled(!model.rerankEnabled)
            // Always the three choices, greyed with the toggle, or when the loaded model has only the standard set.
            Picker("語意校正強度", selection: bind(model.rerankLevel, model.setRerankLevel)) {
                Text("保守").tag(RerankLevel.conservative)
                Text("標準").tag(RerankLevel.standard)
                Text("積極").tag(RerankLevel.aggressive)
            }
            .pickerStyle(.segmented)
            .disabled(!model.rerankLevelEnabled)
            Toggle(MenuText.demote, isOn: bind(model.demote, model.setDemote))
        }
        Section("送出的文字") {
            Toggle(isOn: bind(model.spacing, model.setSpacing)) { Titled(MenuText.spacing, MenuText.spacingNote) }
            Toggle(MenuText.simplifiedOutput, isOn: bind(model.simplifiedOutput, model.setSimplifiedOutput))
        }
        // The rules of complete Zhuyin; 手機式 always lists every candidate of the whole composition and has its own English.
        if !model.mobile {
            Section("候選字") {
                // docs/spec/keys-and-composition.md §6.1: the range of Space and Down; an open window keeps its own. Greyed in pinyin mode.
                Toggle(isOn: bind(model.candidateForward, model.setCandidateForward)) {
                    Titled(SettingsModel.candidateForwardTitle, SettingsModel.candidateForwardNote)
                }
                .disabled(!model.candidateForwardEnabled)
                Toggle(MenuText.prediction, isOn: bind(model.prediction, model.setPrediction))
                // docs/spec/prediction.md §9.4: right under 即時預測, greyed (setting kept) while it is off or in Flypy/Pinyin; not in the menu.
                Toggle(isOn: bind(model.browserFirstSyllable, model.setBrowserFirstSyllable)) {
                    Titled(MenuText.browserFirstSyllable, MenuText.browserFirstSyllableNote)
                }
                .disabled(!model.browserFirstSyllableEnabled)
                // Greyed while the prediction row is off or in Flypy (docs/spec/prediction.md §6).
                if model.showsAbbreviation {
                    Toggle(isOn: bind(model.abbreviation, model.setAbbreviation)) {
                        Titled(MenuText.abbreviation, MenuText.abbreviationNote + MenuText.abbreviationExamples.joined(separator: "；"))
                    }
                    .disabled(!model.abbreviationEnabled)
                }
            }
            // Greyed (setting kept) when the layout is Eten or Pinyin, like the menu item (docs/spec/english-mixed.md §1.1, §11).
            Section("中英混打") {
                    Toggle(MenuText.english, isOn: Binding(get: { model.english }, set: { model.setEnglish($0) }))
                        .disabled(!model.englishEnabled)
                    // docs/spec/english-mixed.md §1.1: one line under the toggle, as the 聊天／書面 note above is written.
                    Text(MenuText.englishDigitsNote)
                        .font(.caption).foregroundStyle(.secondary)
                    Toggle(SettingsModel.englishRawPreeditTitle, isOn: Binding(get: { model.englishRawPreedit }, set: { model.setEnglishRawPreedit($0) }))
                        .disabled(!model.englishRawPreeditEnabled)
                    Text(SettingsModel.englishRawPreeditNote)
                        .font(.caption).foregroundStyle(.secondary)
                    // docs/spec/english-mixed.md §1.1, §3.2: before the key-order choice; greyed unless key-order is enabled and on, since (b) needs it on.
                    Toggle(MenuText.englishReversalGuard, isOn: Binding(get: { model.englishReversalGuard }, set: { model.setEnglishReversalGuard($0) }))
                        .disabled(!model.englishReversalGuardEnabled)
                    Text(MenuText.englishReversalGuardNote)
                        .font(.caption).foregroundStyle(.secondary)
                    // docs/spec/english-mixed.md §11 with docs/spec/english-mixed.md §11: under the toggle, with a line of what it costs; greyed on the
                    // toggle's condition and while the toggle is off.
                    Toggle(MenuText.englishKeyOrder, isOn: Binding(get: { model.englishKeyOrder }, set: { model.setEnglishKeyOrder($0) }))
                        .disabled(!model.englishKeyOrderEnabled)
                    Text(MenuText.englishKeyOrderNote)
                        .font(.caption).foregroundStyle(.secondary)
                    Toggle(MenuText.englishOverwrite, isOn: Binding(get: { model.englishOverwrite }, set: { model.setEnglishOverwrite($0) }))
                        .disabled(!model.englishOverwriteEnabled)
                    Text(MenuText.englishOverwriteNote)
                        .font(.caption).foregroundStyle(.secondary)
            }
        }
                // docs/spec/lexicon-and-packs.md §4.2, §4.3: every pack switch lives here (the input menu only names the loaded packs); new packs join this section.
                Section("詞包") {
                    Toggle(MenuText.acgPack, isOn: Binding(get: { model.acgPack }, set: { model.setAcgPack($0) }))
                    if let line = model.acgDataLine {
                        Text(line).font(.caption).foregroundStyle(.secondary)
                    }
                    // Next to the other word pack; off until chosen (docs/spec/lexicon-and-packs.md §7.2, §4.1, §4.2).
                    Toggle(MenuText.quotePack, isOn: Binding(get: { model.quotePack }, set: { model.setQuotePack($0) }))
                    Toggle(MenuText.itPack, isOn: Binding(get: { model.itPack }, set: { model.setItPack($0) }))
                    Toggle(MenuText.beautyPack, isOn: Binding(get: { model.beautyPack }, set: { model.setBeautyPack($0) }))
                    Toggle(MenuText.memePack, isOn: Binding(get: { model.memePack }, set: { model.setMemePack($0) }))
                    Toggle(MenuText.medicalPack, isOn: Binding(get: { model.medicalPack }, set: { model.setMedicalPack($0) }))
                    Toggle(MenuText.legalPack, isOn: Binding(get: { model.legalPack }, set: { model.setLegalPack($0) }))
                    Toggle(MenuText.astroPack, isOn: Binding(get: { model.astroPack }, set: { model.setAstroPack($0) }))
                    Toggle(MenuText.acgmemePack, isOn: Binding(get: { model.acgmemePack }, set: { model.setAcgmemePack($0) }))
                }
                // docs/spec/decoder.md §6.1: all off by default. The adjacent-key checkbox is greyed (value kept) in the Eten layout, where
                // the core does nothing with it.
                Section("模糊輸入") {
                    ForEach(0..<Self.fuzzyPairs.count, id: \.self) { bit in
                        Toggle(Self.fuzzyPairs[bit], isOn: fuzzyBinding(bit))
                            .disabled(!model.fuzzySoundEnabled)
                    }
                    Toggle("鄰鍵打錯", isOn: fuzzyBinding(4))
                        .disabled(!model.fuzzyAdjacentEnabled)
                    // Bit 5: works in Zhuyin layouts (`standard` / `eten`), greyed in Flypy.
                    Toggle("單一注音打錯", isOn: fuzzyBinding(5))
                        .disabled(!model.fuzzyOneSymEnabled)
                    // docs/spec/decoder.md §6.6: on by default; a native checkbox like the others in the section (third-tone and colloquial sandhi, one switch).
                    Toggle(SettingsModel.tone3Title, isOn: Binding(get: { model.tone3 }, set: { model.setTone3($0) }))
                    Text(SettingsModel.oneSymNote)
                        .font(.caption).foregroundStyle(.secondary)
                    Text("鄰鍵打錯：打出詞庫沒有的讀音時，改用鍵盤上左右相鄰的鍵來猜；只適用標準鍵盤排列。開著時 go、cp、cup 這類字會被收成中文，不會變英文；要英文就按住 Shift 打，或把這個關掉。" + SettingsModel.tone3Note)
                        .font(.caption).foregroundStyle(.secondary)
                }
    }

    // MARK: 外觀

    @ViewBuilder private var appearance: some View {
                Section {
                    // The real bar's glass, cells and tint decision (the depth over an app while typing was not compared).
                    HStack {
                        Spacer()
                        TintPreview(value: model.glassTint).fixedSize()
                        Spacer()
                    }
                    .padding(.vertical, 18)
                }
                Section("候選窗") {
                    // Before the glass tint (docs/spec/macos-shell.md §8.6.1). A candidate window already open keeps its orientation, so the next one uses the new setting. (The core also turns a prediction row on screen, but a click in this window is inferred, not measured, to commit the composition and hide the panel first.)
                    Picker("方向", selection: Binding(get: { model.candidateVertical }, set: { model.setCandidateVertical($0) })) {
                        Text("橫排").tag(false)
                        Text("直排").tag(true)
                    }
                    .pickerStyle(.segmented)
                    // The end icons are Syrtis's (TokenBar GlassTintControl.swift): outline at the clear end, filled at the deep
                    // end, in an HStack beside the slider. As the Slider's own value labels inside a grouped Form both came out
                    // filled on device. The slider keeps the regular size (Syrtis's is .small), as checked on
                    // device. The icons are decoration, hidden from VoiceOver; the slider carries the label.
                    LabeledContent("玻璃深淺") {
                        HStack(spacing: Self.tintIconSpacing) {
                            Image(systemName: "rectangle.on.rectangle")
                                .foregroundStyle(.secondary)
                                .accessibilityHidden(true)
                            Slider(value: Binding(get: { model.glassTint }, set: { model.setGlassTint($0) }), in: 0...1)
                                .accessibilityLabel("候選窗玻璃深淺")
                            Image(systemName: "rectangle.fill.on.rectangle.fill")
                                .foregroundStyle(.secondary)
                                .accessibilityHidden(true)
                        }
                    }
                }
        Section {
            Text("候選窗的反白用系統的強調色，並跟著系統的深淺色、減少透明度與增加對比。").font(.callout).foregroundStyle(.secondary)
        }
    }

    // MARK: 選字記憶

    @ViewBuilder private var memory: some View {
        Section {
            if model.pausedSecure { Label(MenuText.pausedSecure, systemImage: "pause.circle") }
            if model.unavailable { Label(MenuText.unavailable, systemImage: "exclamationmark.triangle") }
            Text("autokey 會記得你選過的字，下次排在前面。只存在這台 Mac，密碼欄與密碼管理程式不記。").foregroundStyle(.secondary)
        }
        Section {
            LabeledContent {
                Button(MenuText.editUserWords) { model.editUserWords() }
            } label: {
                Titled(MenuText.userWords, MenuText.userWordsNote)
            }
        }
        Section {
            Toggle(MenuText.excludeBackup, isOn: bind(model.backupExcluded, model.setBackupExcluded))
            LabeledContent("清除所有選字記憶") { Button("清除…", role: .destructive) { model.clear() } }
        }
    }

    /// One 模糊輸入 checkbox's binding (bit `bit` of the flags).
    private func fuzzyBinding(_ bit: Int) -> Binding<Bool> {
        Binding(get: { (model.fuzzyFlags >> UInt32(bit)) & 1 == 1 }, set: { model.setFuzzy(bit: bit, $0) })
    }
    /// The preview's text area: wide enough for a line of the log in the caption monospaced font; not measured against a reference.
    private static let diagPreviewSize = CGSize(width: 460, height: 320)
}

/// A 狀態 row: whether something works, as a mark and in words.
private struct StatusRow: View {
    let title: String
    let ok: Bool
    let text: String

    var body: some View {
        LabeledContent(title) {
            HStack(spacing: 5) {
                Image(systemName: ok ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                    .foregroundStyle(ok ? Color.green : Color.orange)
                    .accessibilityHidden(true)
                Text(text)
            }
        }
    }
}

/// The 關於 page (docs/spec/macos-shell.md §9): version, the bundled models, where the program comes from and its licence. The checks and
/// the updates are autokey 更新.app's (docs/spec/macos-autokey.md §2).
private struct AboutSections: View {
    private static let source = URL(string: "https://github.com/1cscar/autokey")!
    private static let releases = URL(string: "https://github.com/1cscar/autokey/releases")!
    private static let upstream = URL(string: "https://github.com/Nanako0129/BopoMola")!
    @ObservedObject var model: SettingsModel

    var body: some View {
        Section("autokey") {
            LabeledContent("版本", value: model.snapshot.versionText)
            if let u = model.updates {
                Toggle(UpdateText.toggle, isOn: Binding(get: { u.autoCheck }, set: { model.setAutoCheck($0) }))
                LabeledContent("上次檢查") {
                    HStack {
                        if let d = u.lastCheck { Text(d, format: .dateTime.month().day().hour().minute()) } else { Text(UpdateText.never) }
                        Button(UpdateText.checkNow) { model.checkNow() }
                    }
                }
            }
            LabeledContent("所有版本") { Link("在 GitHub 查看", destination: Self.releases) }
            Text(model.updates == nil ? UpdateText.localBuild : UpdateText.note).font(.caption).foregroundStyle(.secondary)
        }
        // docs/spec/models.md §1; no section when models.tsv is missing or unreadable.
        if !model.snapshot.models.isEmpty {
            Section("模型") {
                ForEach(model.snapshot.models, id: \.file) { row in LabeledContent { Text(verbatim: row.code) } label: { Text(verbatim: row.name) } }
            }
        }
        Section("授權") {
            LabeledContent("程式") { Text("GNU AGPL 3.0") }
            LabeledContent("原始碼") { Link("1cscar/autokey", destination: Self.source) }
            LabeledContent("改自") { Link("BopoMola（善解輸入法）", destination: Self.upstream) }
            Text("BopoMola 以 Apache-2.0 授權，與 autokey 沒有隸屬關係。詞庫與模型的授權與出處在 App 的 Resources/LICENSES。")
                .font(.caption).foregroundStyle(.secondary)
        }
    }
}

/// The name and icon of one app in the 個別設定的 App list (docs/spec/macos-shell.md §9.3), looked up here so `SettingsModel` and
/// the tests never touch NSWorkspace. An app that is gone shows its bundle ID and the generic app icon. This code logs nothing;
/// whether the system's LaunchServices lookup logs the queried bundle ID is unverified (to be checked on a device; docs/spec/macos-shell.md §6.1).
struct AppLabel {
    let name: String
    let icon: NSImage

    init(bundle: String) {
        if let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: bundle) {
            name = FileManager.default.displayName(atPath: url.path)
            icon = NSWorkspace.shared.icon(forFile: url.path)
        } else {
            name = bundle
            icon = NSWorkspace.shared.icon(for: .applicationBundle)
        }
    }
}

/// `AppLabel`s by bundle ID, so the list looks an app up once rather than on every redraw (a glass tint drag redraws the whole
/// form). Only bundle IDs not seen yet are looked up; ones no longer listed are forgotten, so a removed and re-added app is
/// looked up again.
@MainActor
final class AppLabels {
    private var byBundle: [String: AppLabel] = [:]

    /// The rows by name, then bundle ID, so equal names keep a fixed order.
    func sorted(_ rows: [AppProfileRow]) -> [(row: AppProfileRow, label: AppLabel)] {
        var kept: [String: AppLabel] = [:]
        let items = rows.map { row in
            let label = byBundle[row.bundle] ?? AppLabel(bundle: row.bundle)
            kept[row.bundle] = label
            return (row: row, label: label)
        }
        byBundle = kept
        return items.sorted {
            let order = $0.label.name.localizedStandardCompare($1.label.name)
            return order == .orderedSame ? $0.row.bundle < $1.row.bundle : order == .orderedAscending
        }
    }
}

/// `SampleCandidateBar` in SwiftUI; the slider value goes in on every update, so it follows a drag.
private struct TintPreview: NSViewRepresentable {
    let value: Double

    func makeNSView(context: Context) -> SampleCandidateBar { SampleCandidateBar() }
    func updateNSView(_ bar: SampleCandidateBar, context: Context) { bar.setTint(value) }
}

