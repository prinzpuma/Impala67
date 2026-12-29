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

/// Zustand der Shell. Offene Tabs und Zurück/Vor regelt der Kern (`TabNav`), gleich für alle Versionen: Ziele sind
/// Seiten-IDs, `chat:<id>` und als Ansichten ohne Tab Bibliothek und Karteikarten. Gespeichert im Kern
/// (`setUiTabs`) und damit auf allen Geräten gleich.
@MainActor @Observable
final class ShellModel {
    private let store: ImpalaStore
    @ObservationIgnored private let nav: TabNav
    private var nowShown: TabState
    var tabs: [String] { nowShown.tabs }
    var active: String? { nowShown.active }
    var sidebarMode: SidebarMode = .files
    var sheet: ShellSheet?
    /// „In neuem Tab öffnen…“ im „+“-Menü: Der nächste Treffer der Suche öffnet in einem neuen Tab.
    var searchInNewTab = false
    /// In der Notiz ist ein Block Eingabefeld: Die Fläche bleibt dann hinter der Tastatur stehen (`RootView`).
    var editingNote = false
    static let libraryTarget = "view:library"
    static let cardsTarget = "view:cards"
    /// Ansicht ohne Tab statt des aktiven Tabs im Hauptbereich, `nil` = Tab bzw. Startseite.
    var standalone: String? { nowShown.current.hasPrefix("view:") ? nowShown.current : nil }
    var libraryOpen: Bool { standalone == Self.libraryTarget }
    var cardsOpen: Bool { standalone == Self.cardsTarget }

    func searchForNewTab() {
        searchInNewTab = true
        sheet = .search
    }

    func openLibrary() { openStandalone(Self.libraryTarget) }

    // funktion: shell.ansichten-ohne-tab
    private func openStandalone(_ target: String) { go(nav.open(entry: target)) }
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

    var canGoBack: Bool {
        if sheet != nil { return true }
        if cardsOpen && cards.view != .decks { return true }
        return !nowShown.back.isEmpty
    }

    var canGoForward: Bool {
        if sheet != nil { return false }
        return !nowShown.forward.isEmpty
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
        go(nav.back())
    }

    func goForward() {
        guard sheet == nil else { return }
        go(nav.forward())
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

    struct HistoryItem: Identifiable {
        let id: Int
        let index: Int
        let title: String
        let icon: String
    }

    func backHistoryItems() -> [HistoryItem] { historyItems(nowShown.back) }
    func forwardHistoryItems() -> [HistoryItem] { historyItems(nowShown.forward) }

    private func historyItems(_ steps: [TabStep]) -> [HistoryItem] {
        let near = steps.prefix(8)
        let infos = computeTabInfos(near.map(\.entry))
        return near.map { step in
            let i = Int(step.place)
            switch step.entry {
            case "home": return HistoryItem(id: i, index: i, title: "Startseite", icon: "home")
            case Self.libraryTarget: return HistoryItem(id: i, index: i, title: "Bibliothek", icon: "library")
            case Self.cardsTarget: return HistoryItem(id: i, index: i, title: "Karteikarten", icon: "cards")
            default:
                let info = infos[step.entry] ?? Self.unnamedTab
                return HistoryItem(id: i, index: i, title: info.title, icon: info.icon)
            }
        }
    }

    func jumpToHistory(_ targetIndex: Int) {
        sheet = nil
        go(nav.jump(place: UInt32(targetIndex)))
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

    /// Seiten oder Chats haben sich geändert: Titel nachziehen, Tabs gelöschter Ziele schließen.
    func refreshTabInfos() { show(nav.refresh()) }

    init(store: ImpalaStore) {
        self.store = store
        chat = ChatModel(core: store.core)
        nav = TabNav(core: store.core)
        let startLibrary = UserDefaults.standard.bool(forKey: "impala67StartLibrary")
        if startLibrary { UserDefaults.standard.set(LibraryMode.hefte.rawValue, forKey: "impala67LibMode") }
        nowShown = nav.restore(shown: startLibrary ? [Self.libraryTarget] : [])
        aiPanelOpen = UserDefaults.standard.bool(forKey: "aiPanelOpen")
        tabInfoMap = computeTabInfos(tabs)
        DevBridge.shared.shell = self
    }

    /// Gespeicherte Tabs haben sich geändert (auch auf einem anderen Gerät); was hier offen ist, bleibt offen.
    func reload() { show(nav.adopt()) }

    private func show(_ next: TabState) {
        if next != nowShown { nowShown = next }
        tabInfoMap = computeTabInfos(tabs)
    }

    /// Eigene Navigation: Seitenleiste passend zum Ziel, Tabs speichern.
    private func go(_ next: TabState) {
        if next.current == Self.cardsTarget { sidebarMode = .cards } else if next.current != "home" { sidebarMode = .files }
        show(next)
        attempt("setUiTabs", { try store.core.setUiTabs(tabs: tabs, activeTabId: active) })
    }

    /// Klick auf einen offenen Tab: wechselt in dessen eigenen Verlauf.
    func openTab(_ tab: String) { go(nav.openTab(tab: tab)) }

    /// Navigation zu einer Seite (Link, Suche, Brotkrumen, Seitenbaum, Bibliothek).
    func open(_ tab: String) { go(nav.open(entry: tab)) }

    /// „In neuem Tab öffnen“ bzw. „＋“.
    func openNewTab(_ tab: String) { go(nav.openNewTab(entry: tab)) }

    /// Tab schließen; war er sichtbar, rückt der Nachbar nach. Die Seitenleiste bleibt, wo sie ist.
    func close(_ tab: String) {
        let sidebar = sidebarMode
        go(nav.close(tab: tab))
        sidebarMode = sidebar
    }

    /// Startseite: kein aktiver Tab, festes Ende von „Zurück“.
    func goHome() {
        sidebarMode = .files
        go(nav.goHome())
    }

    /// Tab per Drag & Drop an die Position eines anderen Tabs verschieben.
    func moveTab(_ fromId: String, to targetId: String) { go(nav.moveTab(tab: fromId, to: targetId)) }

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

}
