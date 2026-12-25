import SwiftUI

/// Startseite wie `homeViewHtml` (home-view.js): oben die Blätter-Mappe und die Karteikarten, darunter Lernzeit und
/// Tagesartikel, ganz unten die Lernanalyse. Vorlage auch `android/app/…/home/`.
struct HomeScreen: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @Environment(SyncController.self) private var sync: SyncController?
    @Environment(DriveController.self) private var drive: DriveController?
    @Environment(\.shellNamespace) private var zoom
    @AppStorage(WeekGoal.key) private var storedGoal = 300
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue
    @AppStorage("impala67_backup_snooze_until") private var backupSnoozeUntil: Double = 0
    @AppStorage("impala67HomeTimeOpen") private var timeOpen = false
    @AppStorage("impala67HomeInsightsOpen") private var insightsOpen = false
    @State private var openArticle: String?
    @State private var backupView: DriveBackupView?
    @State private var sheet: Sheet?
    /// Zählt je Minute: Begrüßung, „vor 5 Min.“ und der Tageswechsel hängen an der Uhr.
    @State private var minute = 0
    private var writer: HomeArticleWriter { .shared }

    private enum Sheet: String, Identifiable {
        case customize, history
        var id: String { rawValue }
    }

    /// Kern-Daten der Startseite; im Hintergrund gelesen (`HomeData.load`), damit der Hauptthread nie
    /// auf die Kern-Sperre wartet, solange Sync oder Checkpoint laufen.
    @State private var data: HomeData?

    /// Neu lesen nur bei Änderungen, die die Startseite zeigt, bei neuem Wochenziel und an einem neuen Tag.
    private var dataKey: [Int] {
        [store.pagesRevision, store.cardsRevision, store.homeRevision, store.remoteRevision, WeekGoal.normalized(storedGoal),
         Calendar.current.ordinality(of: .day, in: .era, for: .now) ?? 0]
    }

    var body: some View {
        let _ = minute
        Group {
            if let data { content(data) } else { Impala.panel }
        }
        .background(Impala.panel)
        .task(id: dataKey) {
            // Kurz sammeln: Ein Sync meldet oft mehrere Änderungen hintereinander.
            if data != nil { try? await Task.sleep(for: .milliseconds(150)) }
            guard !Task.isCancelled else { return }
            let core = store.core, goal = WeekGoal.normalized(storedGoal)
            let loaded = await Task.detached(priority: .userInitiated) { HomeData.load(core, goalMin: goal) }.value
            if !Task.isCancelled { data = loaded }
        }
    }

    private func content(_ data: HomeData) -> some View {
        GeometryReader { geo in
            let m = HomeMetrics(
                size: geo.size, compact: density == AppDensity.compact.rawValue,
                pins: !data.pins.isEmpty, alert: data.conflicts > 0 || backupHint != nil, analysis: data.analysis != nil
            )
            ScrollView {
                VStack(alignment: .leading, spacing: m.gap) {
                    head(data, m).riseIn(0)
                    alerts(data)
                    upperRow(data, m).riseIn(1)
                    if !data.pins.isEmpty { PinRow(pins: data.pins) { shell.open($0) }.riseIn(2) }
                    lowerRow(data, m).riseIn(2)
                    if let analysis = data.analysis {
                        HomeAnalysisFold(analysis: analysis, m: m, open: insightsOpen, onToggle: { fold { insightsOpen.toggle() } }) {
                            shell.openCards(.review(deck: $0))
                        }
                        .riseIn(3)
                    }
                }
                .frame(width: m.width)
                .padding(.top, m.compact ? Space.s4 : 26)
                .padding(.bottom, 32)
                .frame(maxWidth: .infinity)
                .animation(.smooth, value: data.conflicts)
                .animation(.smooth, value: backupHint?.level)
                .animation(.smooth, value: writer.phase == .busy)
            }
        }
        .background(Impala.panel)
        .sheet(item: $sheet) { s in
            switch s {
            case .customize: HomeCustomizeSheet().environment(store)
            case .history: ArticleHistorySheet().environment(store).environment(shell)
            }
        }
        .task {
            // Tagesartikel: ein Versuch je App-Start, automatisch nur bei erreichbarer KI.
            shell.chat.refreshModels()
            writer.ensure(core: store.core, chat: shell.chat)
            while !Task.isCancelled {
                await refreshBackupStatus()
                try? await Task.sleep(for: .seconds(60))
                minute += 1
            }
        }
        // Nicht bei jeder Änderung (jeder Strich, jeder Buchstabe): Minutentakt und Sync-/Drive-Wechsel reichen.
        .onChange(of: sync?.state) { _, _ in Task { await refreshBackupStatus() } }
        .onChange(of: drive?.connected) { _, _ in Task { await refreshBackupStatus() } }
        .onChange(of: drive?.running) { _, _ in Task { await refreshBackupStatus() } }
    }

    // MARK: Abschnitte

    private func head(_ data: HomeData, _ m: HomeMetrics) -> some View {
        HStack(spacing: Space.s1) {
            Text("\(HomeFormat.greet())\(data.settings.name.isEmpty ? "" : ", " + data.settings.name).")
                .font(.system(size: m.compact ? 22 : 26, weight: .semibold))
                .kerning(-0.26)
                .foregroundStyle(Impala.text)
            Spacer(minLength: Space.s4)
            newPageMenu { TonalLabel("+ Neue Seite") }
            Button { sheet = .customize } label: {
                Icon("gear", size: 17).foregroundStyle(Impala.text2).frame(width: 44, height: 44).contentShape(Circle())
            }
            .buttonStyle(.plain)
            .hoverEffect(.highlight)
            .accessibilityLabel("Startseite anpassen")
        }
    }

    @ViewBuilder
    private func alerts(_ data: HomeData) -> some View {
        if data.conflicts > 0 {
            ConflictAlert(count: data.conflicts) { shell.sheet = .conflicts }
                .zoomSource(ShellSheet.conflicts, zoom)
                .riseIn(1)
                .transition(.opacity.combined(with: .move(edge: .top)))
        }
        if let view = backupHint {
            BackupAlert(
                view: view,
                onBackup: {
                    if view.level == .stale {
                        sync?.syncNow()
                        if drive?.connected == true { Task { await drive?.sync() } }
                    }
                    shell.sheet = .settings
                },
                onLater: {
                    let snooze = view.snoozeMs > 0 ? view.snoozeMs : 3 * 86_400_000
                    backupSnoozeUntil = Date().timeIntervalSince1970 * 1000 + snooze
                }
            )
            .riseIn(1)
            .transition(.opacity.combined(with: .move(edge: .top)))
        }
    }

    /// Mappe und Karteikarten, breit nebeneinander.
    private func upperRow(_ data: HomeData, _ m: HomeMetrics) -> some View {
        let layout = m.narrow ? AnyLayout(VStackLayout(spacing: m.gap)) : AnyLayout(HStackLayout(alignment: .top, spacing: m.gap))
        return layout {
            if data.sheets.isEmpty {
                newPageMenu { EmptyTray(width: m.left, height: m.top) }
            } else {
                HomeTray(sheets: data.sheets, width: m.left, height: m.top, compact: m.compact) { shell.open($0) }
            }
            HomeDeck(data: data, m: m, onStudy: { shell.openCards(.review(deck: nil)) }) {
                shell.cards.editor = CardEditorTarget(cardId: nil, deck: nil)
            }
        }
    }

    /// Lernzeit und Tagesartikel: nebeneinander, solange beide zugeklappt sind; aufgeklappt über die ganze Breite.
    private func lowerRow(_ data: HomeData, _ m: HomeMetrics) -> some View {
        let visible = ArticleTeaser.isVisible(data.articles, writer)
        let reading = HomeArticleWriter.current(data.articles).flatMap { $0.readAt == nil && $0.id == openArticle ? $0 : nil }
        let beside = visible && !m.narrow && !timeOpen && reading == nil
        let layout = beside ? AnyLayout(HStackLayout(alignment: .top, spacing: m.gap)) : AnyLayout(VStackLayout(spacing: m.gap))
        let goal = WeekGoal.normalized(storedGoal)
        return layout {
            Group {
                if timeOpen {
                    StudyTimeCard(time: data.study, goalMin: goal, m: m, onClose: { fold { timeOpen = false } }) { storedGoal = WeekGoal.next(after: goal) }
                } else {
                    StudyTimeTeaser(time: data.study, goalMin: goal, m: m) { fold { timeOpen = true } }
                }
            }
            .frame(width: beside ? m.left : m.width)
            if let reading {
                ArticleCard(article: reading, count: data.articles.count, onClose: { fold { openArticle = nil } }) { sheet = .history }
            } else if visible {
                ArticleTeaser(
                    articles: data.articles, writer: writer, m: m,
                    onOpen: { fold { openArticle = HomeArticleWriter.current(data.articles)?.id } },
                    onRetry: { writer.retry(core: store.core, chat: shell.chat) },
                    onHistory: { sheet = .history }
                )
                .frame(width: beside ? m.right : m.width)
            }
        }
        // Gleich hohe Karten: Die Reihe ist so hoch wie die höhere, beide füllen sie.
        .fixedSize(horizontal: false, vertical: true)
    }

    // MARK: Bedienung

    private func newPageMenu<L: View>(@ViewBuilder label: () -> L) -> some View {
        Menu {
            MenuItem("Notiz", icon: "note") { create(.note) }
            MenuItem("Heft", icon: "notebook") { create(.heft) }
            TemplateMenuSection(create: create)
        } label: { label() }
            .buttonStyle(.plain)
    }

    private func create(_ choice: NewPageChoice) {
        if let id = store.core.createNew(choice, parent: nil, workspace: nil) { shell.openNewTab(id) }
    }

    private func fold(_ change: () -> Void) {
        if AppMotion.isReduced { change() } else { withAnimation(.snappy(duration: 0.3), change) }
    }

    /// Backup-Hinweis, falls gerade einer fällig und nicht auf „Später“ gestellt ist.
    private var backupHint: DriveBackupView? {
        guard let backupView, backupView.needsHint, Date().timeIntervalSince1970 * 1000 >= backupSnoozeUntil else { return nil }
        return backupView
    }

    private func refreshBackupStatus() async {
        let core = store.core
        let cfSeq = sync?.uploadedSeq()
        let driveActive = (drive?.connected == true) || (drive?.needsLogin == true)
        let nowMs = Date().timeIntervalSince1970 * 1000
        let v = await Task.detached(priority: .utility) {
            driveBackupView(core: core, cloudflareUploadedSeq: cfSeq, driveActive: driveActive, nowMs: nowMs)
        }.value
        self.backupView = v
    }
}

/// `.hv-alert`: gelbe Pille „N Sync-Konflikte warten auf deine Entscheidung.“ mit „Lösen“.
private struct ConflictAlert: View {
    let count: Int
    let onSolve: () -> Void
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        HStack(spacing: Space.s4) {
            Text(ConflictText.homeAlert(count)).contentTransition(.numericText())
            Spacer(minLength: 0)
            Button("Lösen", action: onSolve)
                .underline()
                .buttonStyle(.plain)
        }
        .font(.system(size: TextSize.sm))
        .foregroundStyle(scheme == .dark ? Impala.warn : Color(uiColor: UIColor(hex: 0x8A6412)))
        .padding(.horizontal, Space.s4)
        .padding(.vertical, Space.s2)
        .background(scheme == .dark ? Impala.warn.opacity(0.12) : Color(uiColor: UIColor(hex: 0xF8EECF)), in: Capsule())
    }
}

/// `.hv-pins`: angeheftete Seiten als Pillen.
private struct PinRow: View {
    let pins: [PageSummary]
    let open: (String) -> Void

    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: Space.s2) {
                ForEach(pins) { p in
                    Button { open(p.id) } label: {
                        PageLabel(page: p, size: TextSize.sm, weight: .medium)
                            .padding(.horizontal, Space.s3)
                            .frame(maxWidth: 220, minHeight: 40)
                            .fixedSize(horizontal: true, vertical: false)
                            .background(Impala.accent.opacity(0.09), in: Capsule())
                    }
                    .pressable()
                }
            }
        }
        .scrollIndicators(.hidden)
        .accessibilityLabel("Angeheftet")
    }
}
