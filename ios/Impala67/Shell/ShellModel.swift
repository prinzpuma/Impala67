import Observation
import SwiftUI

/// Was links in der Seitenleiste steht (Pillen oben, wie `renderTopbar` der PWA).
enum SidebarMode { case files, chats, cards }

extension EnvironmentValues {
    /// Namensraum der Shell: Sheets zoomen aus dem Knopf, der sie geöffnet hat.
    @Entry var shellNamespace: Namespace.ID? = nil
}

/// Overlays der Shell (Suche, Papierkorb …).
enum ShellSheet: String, Identifiable {
    case search, trash, settings, graph, conflicts
    var id: String { rawValue }
}

/// Offene Tabs wie `web/tabs.js` (und `ShellNav.kt`): Seiten-IDs bzw. `chat:<id>`. Bibliothek und
/// Karteikarten sind Ansichten ohne Tab (`openView` der PWA).
/// Gespeichert im Kern (`setUiTabs`) und damit auf allen Geräten gleich; höchstens 12.
@MainActor @Observable
final class ShellModel {
    private let store: ImpalaStore
    private(set) var tabs: [String] = []
    private(set) var active: String?
    var sidebarMode: SidebarMode = .files
    var sheet: ShellSheet?
    /// „In neuem Tab öffnen…“ im „+“-Menü: Der nächste Treffer der Suche öffnet in einem neuen Tab.
    var searchInNewTab = false
    /// Ansicht ohne Tab statt des aktiven Tabs im Hauptbereich: [libraryTarget] oder [cardsTarget]
    /// (so auch im Verlauf), `nil` = Tab bzw. Startseite.
    private(set) var standalone: String?
    var libraryOpen: Bool { standalone == Self.libraryTarget }
    var cardsOpen: Bool { standalone == Self.cardsTarget }

    func searchForNewTab() {
        searchInNewTab = true
        sheet = .search
    }

    func openLibrary() { openStandalone(Self.libraryTarget) }

    // funktion: shell.ansichten-ohne-tab
    /// Wie `openView` der PWA: Aus einem Tab heraus beginnt ein neuer Pfad ab Start, der Tab bleibt unberührt.
    private func openStandalone(_ target: String) {
        sidebarMode = target == Self.cardsTarget ? .cards : .files
        guard standalone != target else { return }
        standalone = target
        active = nil
        if activeSlot != nil {
            homeHistory = TabHistory.home(target)
            activeSlot = nil
        } else {
            pushHistory(target)
        }
        refreshTabInfos()
    }
    /// Karteikarten: Stapelübersicht, Lernen, Stapel-Dialoge, Karten-Editor.
    let cards = CardsModel()
    /// Chat des KI-Panels rechts; hält auch die Modell-Liste (Status-Chip, Modellmenü, Einstellungen).
    let chat: ChatModel
    /// KI-Panel rechts aufgeklappt (Sparkles-Knopf unten rechts, `body.panel-collapsed` der PWA).
    private(set) var aiPanelOpen = false
    /// Eigener Chat je Tab `chat:<id>` (wie `viewModel {}` je Ziel in Android): Laufen, Entwurf und Eingabe
    /// bleiben beim Tabwechsel erhalten und kommen dem Panel-Chat nicht in die Quere.
    @ObservationIgnored private var tabChats: [String: ChatModel] = [:]
    private static let sidebarCollapsedKey = "impala67SidebarCollapsed"
    /// Seitenleiste ein-/ausgeklappt (☰ wie `#btnSidebarToggle`).
    // funktion: shell.seitenleiste-merken
    var columns: NavigationSplitViewVisibility = UserDefaults.standard.bool(forKey: ShellModel.sidebarCollapsedKey) ? .detailOnly : .all {
        didSet {
            if columns != oldValue {
                UserDefaults.standard.set(columns == .detailOnly, forKey: Self.sidebarCollapsedKey)
            }
        }
    }

    // MARK: Toasts

    /// App-weite kurze Meldung unten (`shell.toasts`), optional mit Aktionsknopf (z. B. „Rückgängig“).
    private(set) var toast: AppToast?
    @ObservationIgnored private var toastTask: Task<Void, Never>?

    func showToast(
        _ text: String,
        style: AppToast.Style = .info,
        actionLabel: String? = nil,
        action: (@MainActor () -> Void)? = nil
    ) {
        let next = AppToast(text: text, style: style, actionLabel: actionLabel, action: action)
        let delay: Duration = action != nil ? .seconds(5) : .milliseconds(2800)
        toast = next
        toastTask?.cancel()
        toastTask = Task { [weak self] in
            do {
                try await Task.sleep(for: delay)
            } catch {
                return
            }
            guard !Task.isCancelled, let self, self.toast?.id == next.id else { return }
            self.toast = nil
            self.toastTask = nil
        }
    }

    func dismissToast() {
        toastTask?.cancel()
        toastTask = nil
        toast = nil
    }

    func toggleSidebar() {
        withAnimation(.spring(duration: 0.35)) { columns = columns == .detailOnly ? .all : .detailOnly }
    }

    private static let maxTabs = 12

    // Tabspezifischer Navigations-Verlauf (wie `web/nav-history.js` / `web/tabs.js`):
    // Jeder Tab hat seinen eigenen Verlauf mit "home" als festem Anfang (Index 0).
    // Gelöschte/ungültige Seiten werden übersprungen.
    private struct TabHistory {
        var entries: [String]
        var index: Int

        static func home(_ first: String? = nil) -> TabHistory {
            if let first, first != "home" {
                return TabHistory(entries: ["home", first], index: 1)
            }
            return TabHistory(entries: ["home"], index: 0)
        }
    }

    static let libraryTarget = "library"
    static let cardsTarget = "cards"

    private var tabHistories: [String: TabHistory] = [:]
    private var homeHistory = TabHistory.home()
    private var activeSlot: String?
    private var initialized = false
    /// Tabs, wie sie zuletzt im Kern standen.
    @ObservationIgnored private var storedTabs: Set<String> = []
    private(set) var hasBackHistory = false
    private(set) var hasForwardHistory = false

    private var currentHistory: TabHistory {
        if let slot = activeSlot, let h = tabHistories[slot] { return h }
        return homeHistory
    }

    private func updateCurrentHistory(_ body: (inout TabHistory) -> Void) {
        if let slot = activeSlot, var h = tabHistories[slot] {
            body(&h)
            tabHistories[slot] = h
        } else {
            body(&homeHistory)
        }
    }

    private func ensureTabHistory(_ tab: String) {
        if tabHistories[tab] == nil {
            tabHistories[tab] = TabHistory.home(tab)
        }
    }

    private func moveTabHistory(from oldId: String, to newId: String) {
        guard oldId != newId else { return }
        if let h = tabHistories.removeValue(forKey: oldId) {
            tabHistories[newId] = h
        }
        if activeSlot == oldId { activeSlot = newId }
    }

    var canGoBack: Bool {
        if sheet != nil { return true }
        if cardsOpen && cards.view != .decks { return true }
        return hasBackHistory
    }

    var canGoForward: Bool {
        if sheet != nil { return false }
        return hasForwardHistory
    }

    func goBack() {
        if sheet != nil {
            sheet = nil
            return
        }
        if cardsOpen && cards.view != .decks {
            withAnimation(.smooth) { cards.back() }
            return
        }
        let prev = prevValidIndex()
        guard prev >= 0 else { return }
        stepHistory(to: prev)
    }

    func goForward() {
        guard sheet == nil else { return }
        let next = nextValidIndex()
        guard next >= 0 else { return }
        stepHistory(to: next)
    }

    func handleEscape() {
        if sheet != nil {
            sheet = nil
            return
        }
        if libraryOpen {
            goBack()
            return
        }
        if cardsOpen && cards.view != .decks {
            withAnimation(.smooth) { cards.back() }
            return
        }
    }

    private func validEntrySet(for entries: [String]) -> (pages: [String: PageSummary], chatTitles: [String: String]) {
        let pageIds = Array(Set(entries.filter {
            $0 != "home" && $0 != Self.libraryTarget && $0 != Self.cardsTarget && !$0.hasPrefix("chat:")
        }))
        let summaries = pageIds.isEmpty ? [] : store.core.pageSummaries(ids: pageIds)
        let pages = Dictionary(summaries.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        let chatTitles: [String: String] = entries.contains { $0.hasPrefix("chat:") }
            ? Dictionary(store.core.chats().map { ($0.id, $0.title) }, uniquingKeysWith: { a, _ in a }) : [:]
        return (pages, chatTitles)
    }

    private func isValidEntry(_ id: String, pages: [String: PageSummary], chatTitles: [String: String]) -> Bool {
        if id == "home" || id == Self.libraryTarget || id == Self.cardsTarget { return true }
        if id.hasPrefix("chat:") { return chatTitles[String(id.dropFirst(5))] != nil }
        return pages[id] != nil
    }

    private func prevValidIndex() -> Int {
        let h = currentHistory
        guard h.index > 0 else { return -1 }
        let (pages, chats) = validEntrySet(for: Array(h.entries[0..<h.index]))
        var i = h.index - 1
        // Auch dieselbe Seite überspringen: Fiel eine gelöschte dazwischen weg, täte der Schritt sonst nichts.
        while i > 0 && (h.entries[i] == h.entries[h.index] || !isValidEntry(h.entries[i], pages: pages, chatTitles: chats)) { i -= 1 }
        return max(i, 0)
    }

    private func nextValidIndex() -> Int {
        let h = currentHistory
        guard h.index + 1 < h.entries.count else { return -1 }
        let (pages, chats) = validEntrySet(for: Array(h.entries[(h.index + 1)...]))
        var i = h.index + 1
        while i < h.entries.count && (h.entries[i] == h.entries[h.index] || !isValidEntry(h.entries[i], pages: pages, chatTitles: chats)) { i += 1 }
        return i < h.entries.count ? i : -1
    }

    private func refreshHistoryValidity() {
        let h = currentHistory
        let (pages, chats) = validEntrySet(for: h.entries)
        var back = false
        var i = h.index - 1
        while i >= 0 {
            if isValidEntry(h.entries[i], pages: pages, chatTitles: chats) { back = true; break }
            i -= 1
        }
        var fwd = false
        var j = h.index + 1
        while j < h.entries.count {
            if h.entries[j] != h.entries[h.index] && isValidEntry(h.entries[j], pages: pages, chatTitles: chats) { fwd = true; break }
            j += 1
        }
        hasBackHistory = back
        hasForwardHistory = fwd
    }

    private func pushEntry(_ target: String, into h: inout TabHistory) {
        if h.index >= 0 && h.index < h.entries.count && h.entries[h.index] == target { return }
        if h.index < h.entries.count - 1 {
            h.entries.removeSubrange((h.index + 1)...)
        }
        h.entries.append(target)
        if h.entries.count > 40 {
            if h.entries.first == "home" {
                h.entries.remove(at: 1)
            } else {
                h.entries.removeFirst()
            }
        }
        h.index = h.entries.count - 1
    }

    private func pushHistory(_ target: String) {
        updateCurrentHistory { pushEntry(target, into: &$0) }
    }

    struct HistoryItem: Identifiable {
        let id: Int
        let index: Int
        let title: String
        let icon: String
    }

    func backHistoryItems() -> [HistoryItem] {
        let h = currentHistory
        guard h.index > 0 else { return [] }
        let (pages, chats) = validEntrySet(for: Array(h.entries[0..<h.index]))
        var items: [HistoryItem] = []
        var i = h.index - 1
        while i >= 0 && items.count < 8 {
            if isValidEntry(h.entries[i], pages: pages, chatTitles: chats) {
                items.append(historyItem(at: i, in: h.entries, pages: pages, chatTitles: chats))
            }
            i -= 1
        }
        return items
    }

    func forwardHistoryItems() -> [HistoryItem] {
        let h = currentHistory
        guard h.index + 1 < h.entries.count else { return [] }
        let (pages, chats) = validEntrySet(for: Array(h.entries[(h.index + 1)...]))
        var items: [HistoryItem] = []
        var i = h.index + 1
        while i < h.entries.count && items.count < 8 {
            if isValidEntry(h.entries[i], pages: pages, chatTitles: chats) {
                items.append(historyItem(at: i, in: h.entries, pages: pages, chatTitles: chats))
            }
            i += 1
        }
        return items
    }

    private func historyItem(at i: Int, in entries: [String], pages: [String: PageSummary], chatTitles: [String: String]) -> HistoryItem {
        let target = entries[i]
        if target == "home" {
            return HistoryItem(id: i, index: i, title: "Startseite", icon: "home")
        }
        if target == Self.libraryTarget {
            return HistoryItem(id: i, index: i, title: "Bibliothek", icon: "library")
        }
        if target == Self.cardsTarget {
            return HistoryItem(id: i, index: i, title: "Karteikarten", icon: "cards")
        }
        if target.hasPrefix("chat:") {
            let chatId = String(target.dropFirst(5))
            let chatTitle = chatTitles[chatId] ?? ""
            return HistoryItem(id: i, index: i, title: chatTitle.isEmpty ? "Chat" : chatTitle, icon: "sparkles")
        }
        guard let p = pages[target] else {
            return HistoryItem(id: i, index: i, title: target, icon: "note")
        }
        return HistoryItem(id: i, index: i, title: PageStyle.title(p), icon: PageStyle.iconName(p))
    }

    func jumpToHistory(_ targetIndex: Int) {
        let h = currentHistory
        guard targetIndex >= 0 && targetIndex < h.entries.count else { return }
        sheet = nil
        stepHistory(to: targetIndex)
    }

    private func stepHistory(to targetIndex: Int) {
        let h = currentHistory
        guard targetIndex >= 0 && targetIndex < h.entries.count else { return }
        updateCurrentHistory { $0.index = targetIndex }
        let target = h.entries[targetIndex]

        if target == "home" {
            standalone = nil
            active = nil
            save()
        } else if target == Self.libraryTarget || target == Self.cardsTarget {
            sidebarMode = target == Self.cardsTarget ? .cards : .files
            standalone = target
            active = nil
            save()
        } else {
            standalone = nil
            sidebarMode = .files
            if let slot = activeSlot, slot != target,
               let slotIdx = tabs.firstIndex(of: slot), !tabs.contains(target) {
                tabs[slotIdx] = target
                moveTabHistory(from: slot, to: target)
            } else if !tabs.contains(target) {
                append(target)
            }
            active = target
            save()
        }
        refreshTabInfos()
    }

    /// KI-Panel rechts ein-/ausklappen (bleibt über Neustarts gemerkt, nur dieses Gerät).
    func setAiPanel(_ open: Bool) {
        withAnimation(.spring(duration: 0.4, bounce: 0.15)) { aiPanelOpen = open }
        UserDefaults.standard.set(open, forKey: "aiPanelOpen")
    }

    // MARK: Chats

    /// Chat des Tabs `chat:<id>`; eine neue ID ergibt einen leeren Chat, der mit der ersten Antwort entsteht.
    func tabChat(_ chatId: String) -> ChatModel {
        if let m = tabChats[chatId] { return m }
        // Chats geschlossener Tabs fallen weg, sobald sie nicht mehr antworten.
        tabChats = tabChats.filter { tabs.contains("chat:" + $0.key) || $0.value.running }
        let m = ChatModel(core: store.core)
        m.open(chatId)
        tabChats[chatId] = m
        return m
    }

    /// Chat der sichtbaren Eingabe: der vorne liegende Chat-Tab, sonst das KI-Panel.
    var activeChat: ChatModel {
        guard let a = active, a.hasPrefix("chat:") else { return chat }
        return tabChat(String(a.dropFirst(5)))
    }

    /// Neuer Chat als Tab (`startNewChat` der PWA): Sidebar „Neuer Chat“, Befehls-Menü.
    func openNewChat() {
        open("chat:" + ChatModel.newId())
    }

    /// „Chat in eigenem Tab öffnen“ (`btnChatExpand`): der Panel-Chat zieht samt Eingabe in einen Tab,
    /// das Panel beginnt leer und klappt ein.
    func movePanelChatToTab() {
        guard !chat.running else { return }
        let id = chat.chatId
        let target = tabChat(id)
        if target.inputDraft.isEmpty { target.inputDraft = chat.inputDraft }
        if target.attachment == nil { target.attachment = chat.attachment }
        chat.inputDraft = ""
        chat.attachment = nil
        chat.newChat()
        setAiPanel(false)
        openNewTab("chat:" + id)
    }

    /// Fremde Änderung an Chats (Sync, Umbenennen): alle Chats ohne laufende Antwort nachladen.
    func chatsChanged() {
        chat.reloadIfIdle()
        for m in tabChats.values { m.reloadIfIdle() }
    }

    /// Antwortet die KI gerade in einem dieser Chats (`chatIsBusy`)? Dann lassen sie sich nicht löschen.
    func chatsBusy(_ ids: Set<String>) -> Bool {
        (chat.running && ids.contains(chat.chatId)) || ids.contains { tabChats[$0]?.running == true }
    }

    /// Chats löschen (nicht während ihrer Antwort) und ihre Tabs schließen.
    func deleteChats(_ ids: Set<String>) {
        let gone = ids.filter { tabChats[$0]?.running != true }
        chat.delete(gone)
        for id in gone {
            tabChats[id] = nil
            close("chat:" + id)
        }
    }

    struct TabItem: Equatable {
        let title: String
        let icon: String
        let emoji: String?
        let kind: PageKind?
    }

    private(set) var tabInfoMap: [String: TabItem] = [:]

    func tabInfo(_ tab: String) -> TabItem {
        if let info = tabInfoMap[tab] { return info }
        let info = computeTabInfo(tab)
        tabInfoMap[tab] = info
        return info
    }

    private func computeTabInfo(_ tab: String) -> TabItem {
        computeTabInfos([tab])[tab] ?? Self.unnamedTab
    }

    private static let unnamedTab = TabItem(title: "Unbenannt", icon: "file", emoji: nil, kind: nil)

    /// PERF: Titel und Icons aller Tabs mit zwei Kern-Aufrufen (Seitenköpfe ohne Inhalt, Chat-Liste ohne
    /// Verlauf). Vorher las jede Änderung jede offene Seite samt Inhalt bzw. jeden Chat samt Nachrichten.
    private func computeTabInfos(_ list: [String]) -> [String: TabItem] {
        var map: [String: TabItem] = [:]
        let pageIds = list.filter { !$0.hasPrefix("chat:") }
        let summaries = pageIds.isEmpty ? [] : store.core.pageSummaries(ids: pageIds)
        let byId = Dictionary(summaries.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        let chatTitles: [String: String] = list.contains { $0.hasPrefix("chat:") }
            ? Dictionary(store.core.chats().map { ($0.id, $0.title) }, uniquingKeysWith: { a, _ in a }) : [:]
        for tab in list {
            if tab.hasPrefix("chat:") {
                let title = chatTitles[String(tab.dropFirst(5))] ?? ""
                map[tab] = TabItem(title: title.isEmpty ? "Chat" : title, icon: "sparkles", emoji: nil, kind: nil)
            } else if let summary = byId[tab] {
                map[tab] = TabItem(title: PageStyle.title(summary), icon: PageStyle.iconName(summary), emoji: PageStyle.emoji(summary), kind: summary.kind)
            } else {
                map[tab] = Self.unnamedTab
            }
        }
        return map
    }

    func refreshTabInfos() {
        var list = tabs
        if let active, !list.contains(active) { list.append(active) }
        tabInfoMap = computeTabInfos(list)
        refreshHistoryValidity()
    }

    init(store: ImpalaStore) {
        self.store = store
        chat = ChatModel(core: store.core)
        aiPanelOpen = UserDefaults.standard.bool(forKey: "aiPanelOpen")
        reload()
        if UserDefaults.standard.bool(forKey: "impala67StartLibrary") {
            UserDefaults.standard.set(LibraryMode.hefte.rawValue, forKey: "impala67LibMode")
            active = nil
            activeSlot = nil
            homeHistory = TabHistory.home(Self.libraryTarget)
            standalone = Self.libraryTarget
            refreshTabInfos()
        }
        DevBridge.shared.shell = self
    }

    /// Vom Kern neu lesen (Start, Änderung auf einem anderen Gerät). Den aktiven Tab gibt nur der Start vor:
    /// Danach bleibt offen, was hier gerade offen ist, auch wenn ein anderes Gerät den Tab wechselt.
    func reload() {
        let ui = store.core.uiTabs()
        let before = active
        // Ein „anki:main“ älterer Versionen fällt heraus: Karteikarten haben keinen Tab mehr.
        var next = ui.tabs.filter { $0 != Self.legacyCardsTab }
        if initialized {
            // Einen neuen, noch leeren Chat kennt der Kern nicht und speichert seinen Tab daher nicht mit.
            for (i, tab) in tabs.enumerated() where !next.contains(tab) {
                let unsavedChat = tab.hasPrefix("chat:") && !storedTabs.contains(tab)
                if unsavedChat || (tab == before && exists(tab)) { next.insert(tab, at: min(i, next.count)) }
            }
        }
        storedTabs = Set(ui.tabs)
        tabs = next
        for t in tabs where tabHistories[t] == nil {
            tabHistories[t] = TabHistory.home(t)
        }
        let tabSet = Set(tabs)
        tabHistories = tabHistories.filter { tabSet.contains($0.key) }
        if let slot = activeSlot, !tabSet.contains(slot) { activeSlot = nil }

        // Startseite oder Bibliothek offen (nicht beim Start): bleibt offen. Der Kern speichert
        // „kein aktiver Tab“ nie — bei offenen Tabs macht der Reducer (`uiTabsSet`) daraus den letzten Tab.
        if (before == nil || standalone != nil) && initialized {
            active = nil
        } else if initialized, let before, tabSet.contains(before) {
            active = before
        } else if let id = ui.activeTabId {
            active = tabs.contains(id) ? id : tabs.first
        } else {
            active = nil
        }
        if !initialized || (active != nil && active != before) {
            initialized = true
            activeSlot = active
        }
        refreshTabInfos()
    }

    private func exists(_ tab: String) -> Bool {
        let (pages, chats) = validEntrySet(for: [tab])
        return isValidEntry(tab, pages: pages, chatTitles: chats)
    }

    /// Klick auf einen bereits offenen Tab (TabBar oder SidebarTabs): wechselt in dessen eigenen Verlauf.
    func openTab(_ tab: String) {
        if sidebarMode == .cards { sidebarMode = .files }
        standalone = nil
        if !tabs.contains(tab) { append(tab) }
        ensureTabHistory(tab)
        if var h = tabHistories[tab], h.entries[h.index] != tab {
            if let idx = h.entries.lastIndex(of: tab) {
                h.index = idx
            } else {
                pushEntry(tab, into: &h)
            }
            tabHistories[tab] = h
        }
        active = tab
        activeSlot = tab
        save()
        refreshTabInfos()
    }

    /// Navigation zu einer Seite (Link, Suche, Brotkrumen, Seitenbaum, Bibliothek).
    func open(_ tab: String) {
        if tab == Self.libraryTarget || tab == Self.cardsTarget {
            openStandalone(tab)
            return
        }
        if tab == "home" {
            goHome()
            return
        }
        let fromView = standalone
        let sourceHist = fromView != nil ? currentHistory : nil

        standalone = nil
        sidebarMode = .files

        if tabs.contains(tab) {
            ensureTabHistory(tab)
            if let fromView, var h = tabHistories[tab] {
                if h.entries[h.index] == tab && (h.index == 0 || h.entries[h.index - 1] != fromView) {
                    h.entries = Array(h.entries[0..<h.index])
                    h.index = max(h.entries.count - 1, 0)
                    pushEntry(fromView, into: &h)
                    pushEntry(tab, into: &h)
                    tabHistories[tab] = h
                } else if h.entries[h.index] != tab {
                    if h.entries[h.index] != fromView { pushEntry(fromView, into: &h) }
                    pushEntry(tab, into: &h)
                    tabHistories[tab] = h
                }
            } else if var h = tabHistories[tab], h.entries[h.index] != tab {
                if let idx = h.entries.lastIndex(of: tab) {
                    h.index = idx
                } else {
                    pushEntry(tab, into: &h)
                }
                tabHistories[tab] = h
            }
            active = tab
            activeSlot = tab
        } else if let a = active, let i = tabs.firstIndex(of: a) {
            // Notion-Default: Inhalt des aktiven Tabs ersetzen und seinen Verlauf fortführen.
            tabs[i] = tab
            moveTabHistory(from: a, to: tab)
            ensureTabHistory(tab)
            if var h = tabHistories[tab] {
                pushEntry(tab, into: &h)
                tabHistories[tab] = h
            }
            active = tab
            activeSlot = tab
        } else {
            // Kein aktiver Tab (Startseite, Bibliothek oder Karteikarten): neuen Tab anlegen, ohne andere Tabs zu überschreiben.
            append(tab)
            if let src = sourceHist {
                var base = Array(src.entries[0...src.index])
                if base.first != "home" { base.insert("home", at: 0) }
                var h = TabHistory(entries: base, index: base.count - 1)
                pushEntry(tab, into: &h)
                tabHistories[tab] = h
            } else {
                tabHistories[tab] = TabHistory.home(tab)
            }
            active = tab
            activeSlot = tab
        }
        save()
        refreshTabInfos()
    }

    /// „In neuem Tab öffnen“ bzw. „＋“.
    func openNewTab(_ tab: String) {
        if sidebarMode == .cards { sidebarMode = .files }
        standalone = nil
        if !tabs.contains(tab) {
            append(tab)
            tabHistories[tab] = TabHistory.home(tab)
        } else {
            ensureTabHistory(tab)
        }
        active = tab
        activeSlot = tab
        save()
        refreshTabInfos()
    }

    func close(_ tab: String) {
        guard let i = tabs.firstIndex(of: tab) else { return }
        tabs.remove(at: i)
        tabHistories.removeValue(forKey: tab)
        if activeSlot == tab { activeSlot = nil }
        if active == tab {
            if let next = tabs.indices.contains(i) ? tabs[i] : tabs.last {
                openTab(next)
                return
            } else {
                active = nil
                homeHistory = TabHistory.home()
            }
        }
        save()
        refreshTabInfos()
    }

    /// Karteikarten zeigen (wie `openAnki` bzw. Klick auf einen Stapel in der Seitenleiste), als Ansicht
    /// ohne Tab; `feynman` lernt im Feynman-Modus (erst erklären, dann aufdecken).
    func openCards(_ view: CardsView, feynman: Bool = false) {
        cards.feynman = feynman
        if case .review = view {
            if case .review = cards.view {} else { cards.reviewReturn = cardsOpen ? cards.view : .decks }
        }
        cards.view = view
        openStandalone(Self.cardsTarget)
    }

    /// Früherer Karten-Tab; steht evtl. noch in gespeicherten Tabs älterer Versionen.
    private static let legacyCardsTab = "anki:main"

    /// Startseite: kein aktiver Tab, festes Ende von „Zurück“.
    func goHome() {
        sidebarMode = .files
        standalone = nil
        active = nil
        activeSlot = nil
        homeHistory = TabHistory.home()
        save()
        refreshTabInfos()
    }

    /// Tab per Drag & Drop an die Position eines anderen Tabs verschieben (`setUiTabs`).
    func moveTab(_ fromId: String, to targetId: String) {
        guard fromId != targetId,
              let from = tabs.firstIndex(of: fromId),
              let to = tabs.firstIndex(of: targetId) else { return }
        let moved = tabs.remove(at: from)
        tabs.insert(moved, at: to)
        save()
    }

    private func append(_ tab: String) {
        tabs.append(tab)
        while tabs.count > Self.maxTabs {
            let evicted = tabs.removeFirst()
            tabHistories.removeValue(forKey: evicted)
            if activeSlot == evicted { activeSlot = nil }
        }
    }

    private func save() {
        attempt("setUiTabs", { try store.core.setUiTabs(tabs: tabs, activeTabId: active) })
    }
}
