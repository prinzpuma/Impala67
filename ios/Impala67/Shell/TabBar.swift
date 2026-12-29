import SwiftUI

/// Tab-Leiste über dem Inhalt (`#tabs` der PWA, `DeskTabBar.kt`): Chips mit Symbol, Titel und ✕,
/// aktiv mit Akzent-Tönung; „+“ öffnet einen neuen Tab. Die Tabs liegen im Kern und gelten auf allen Geräten.
struct TabBar: View {
    var reiter: Bool = false

    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @AppStorage(AppTabsPosition.key) private var tabsPosition = AppTabsPosition.top.rawValue
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue
    @Namespace private var highlight

    var body: some View {
        let _ = store.pageMetaRevision
        let isCompact = density == AppDensity.compact.rawValue
        HStack(alignment: reiter ? .bottom : .center, spacing: Space.s1) {
            HStack(spacing: 2) {
                Button { shell.toggleSidebar() } label: {
                    Icon("columns", size: 16)
                        .foregroundStyle(Impala.text2)
                        .frame(width: 30, height: 30)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .hoverEffect(.highlight)
                .accessibilityLabel("Linke Spalte ein-/ausklappen")

                Button { shell.goBack() } label: {
                    Icon("chevron-left", size: 15)
                        .foregroundStyle(shell.canGoBack ? Impala.text : Impala.text2.opacity(0.35))
                        .frame(width: 28, height: 30)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .disabled(!shell.canGoBack)
                .hoverEffect(.highlight)
                .contextMenu {
                    ForEach(shell.backHistoryItems()) { item in
                        MenuItem(item.title, icon: item.icon) { shell.jumpToHistory(item.index) }
                    }
                }
                .accessibilityLabel("Zurück")

                Button { shell.goForward() } label: {
                    Icon("chevron-right", size: 15)
                        .foregroundStyle(shell.canGoForward ? Impala.text : Impala.text2.opacity(0.35))
                        .frame(width: 28, height: 30)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .disabled(!shell.canGoForward)
                .hoverEffect(.highlight)
                .contextMenu {
                    ForEach(shell.forwardHistoryItems()) { item in
                        MenuItem(item.title, icon: item.icon) { shell.jumpToHistory(item.index) }
                    }
                }
                .accessibilityLabel("Vor")
            }
            .padding(.bottom, reiter ? 3 : 0)

            if tabsPosition == AppTabsPosition.sidebar.rawValue {
                // In der PWA (.tabs-in-sidebar): #tabbar hat .tabstrip { display: none }.
                // Zeigt nur die Navigationsknöpfe ☰ ‹ › (kein redundanter Titel, kein Doppel-Plus).
                Spacer()
            } else {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(alignment: reiter ? .bottom : .center, spacing: reiter ? 2 : 4) {
                        ForEach(shell.tabs, id: \.self) { tab in
                            TabChip(
                                info: info(tab),
                                active: !shell.libraryOpen && tab == shell.active,
                                reiter: reiter,
                                ns: highlight,
                                onOpen: { shell.openTab(tab) },
                                onClose: { shell.close(tab) }
                            )
                            .draggable(tab)
                            .dropDestination(for: String.self) { items, _ in
                                guard let from = items.first, shell.tabs.contains(from) else { return false }
                                withAnimation(.snappy(duration: 0.25)) { shell.moveTab(from, to: tab) }
                                return true
                            }
                            .transition(.asymmetric(
                                insertion: .scale(scale: 0.85).combined(with: .opacity),
                                removal: .opacity.combined(with: .scale(scale: 0.9))
                            ))
                        }

                        // „+“ sitzt wie `#btnTabNew` direkt hinter dem letzten Tab (inkl. Neuer Chat wie PWA/DeskTabBar)
                        Menu {
                            MenuItem("Neuer Chat", icon: "sparkles") {
                                shell.openNewTab("chat:\(UUID().uuidString)")
                            }
                            MenuItem("Neue Notiz", icon: "note") { newPage(.note) }
                            MenuItem("Neues Heft", icon: "notebook") { newPage(.heft) }
                            TemplateMenuSection(create: newPage)
                            MenuItem("In neuem Tab öffnen…", icon: "search") { shell.searchForNewTab() }
                        } label: {
                            Icon("plus", size: 15)
                                .foregroundStyle(Impala.text2)
                                .frame(width: 30, height: 30)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .hoverEffect(.highlight)
                        .accessibilityLabel("Neuen Tab öffnen")
                        .padding(.leading, 2)
                        .padding(.bottom, reiter ? 3 : 0)
                    }
                    .padding(.leading, reiter ? Space.s1 : 0)
                    .animation(.bouncy(duration: 0.35), value: shell.tabs)
                    .animation(.smooth(duration: 0.3), value: shell.active)
                }
            }

            // Fest neben den scrollenden Tabs, nur bei ausgeblendeter Statusleiste.
            StatusClock()
                .padding(.bottom, reiter ? 9 : 0)
        }
        .padding(reiter ? 0 : (isCompact ? 4 : 6))
        .frame(minHeight: reiter ? 0 : (isCompact ? 36 : 42))
        .background(reiter ? Color.clear : Impala.panel)
    }

    private func info(_ tab: String) -> (title: String, icon: String, emoji: String?) {
        let item = shell.tabInfo(tab)
        return (item.title, item.icon, item.emoji)
    }

    private func newPage(_ choice: NewPageChoice) {
        if let id = store.core.createNew(choice, parent: nil, workspace: nil) { shell.openNewTab(id) }
    }
}

private struct TabChip: View {
    let info: (title: String, icon: String, emoji: String?)
    let active: Bool
    let reiter: Bool
    let ns: Namespace.ID
    let onOpen: () -> Void
    let onClose: () -> Void

    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue

    var body: some View {
        let isCompact = density == AppDensity.compact.rawValue
        let reiterShape = UnevenRoundedRectangle(
            topLeadingRadius: Radius.sm, bottomLeadingRadius: 0,
            bottomTrailingRadius: 0, topTrailingRadius: Radius.sm,
            style: .continuous
        )
        HStack(spacing: 6) {
            if let emoji = info.emoji { Text(emoji).font(.system(size: TextSize.xs)) } else { Icon(info.icon, size: 14) }
            Text(info.title)
                .font(.system(size: isCompact ? TextSize.sm : TextSize.base))
                .lineLimit(1)
            Button(action: onClose) {
                Icon("x", size: 12)
                    .frame(width: 20, height: 20)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .hoverEffect(.highlight)
            .accessibilityLabel("Tab schließen")
        }
        .foregroundStyle(active ? Impala.text : Impala.text2)
        .padding(.leading, isCompact ? 10 : 12)
        .padding(.trailing, 4)
        .frame(minWidth: 96, maxWidth: 260, minHeight: reiter ? (active ? 33 : 30) : (isCompact ? 28 : 30), alignment: .leading)
        .background {
            if reiter {
                reiterShape.fill(active ? Impala.panel : Impala.surface)
            } else if active {
                RoundedRectangle(cornerRadius: Radius.sm, style: .continuous)
                    .fill(Impala.activeTint)
                    .matchedGeometryEffect(id: "tab", in: ns)
            }
        }
        .overlay {
            if reiter {
                reiterShape.stroke(Impala.edgeSoft, lineWidth: 1)
            }
        }
        .padding(.bottom, reiter && !active ? 1 : 0)
        .contentShape(RoundedRectangle(cornerRadius: Radius.sm))
        .onTapGesture(perform: onOpen)
        .hoverEffect(.highlight)
    }
}
