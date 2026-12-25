import SwiftUI

/// Was die Startseite aus dem Kern liest (ein Hintergrund-Aufruf statt vieler im `body`).
struct HomeData {
    let settings: HomeSettings
    let articles: [HomeArticleInfo]
    let conflicts: Int
    /// Zuletzt bearbeitete Seiten für die Blätter-Mappe, neueste zuerst.
    let sheets: [HomeSheet]
    let pins: [PageSummary]
    /// Heute offene Karten (neu + lernen + wiederholen) und die geschätzten Minuten dafür.
    let open: Int
    let openMin: Int
    let hasCards: Bool
    let recall: HomeRecall?
    let study: StudyTime
    /// Lernanalyse; nil, solange es noch gar keine Lerndaten gibt.
    let analysis: HomeAnalysis?

    /// Blätter in der Mappe (`HOME_SHEETS` in home-view.js).
    private static let sheetCount: UInt32 = 7

    static func load(_ core: ImpalaCore, goalMin: Int) -> HomeData {
        let settings = HomeSettings.read(core)
        let queue = core.studyQueue(deck: nil, utcOffsetMinutes: Deck.utcOffset, mix: false)
        let open = Int(queue.new + queue.learn + queue.review)
        let study = StudyTime.load(core)
        return HomeData(
            settings: settings,
            articles: settings.article ? core.homeArticles(limit: 30) : [],
            conflicts: Int(core.conflictCount()),
            sheets: core.homeSheets(limit: sheetCount),
            pins: Array(core.favoritePages().prefix(6)),
            open: open,
            openMin: Int(core.cardsMinutes(open: UInt32(open))),
            hasCards: core.hasCards(),
            recall: core.homeRecall(nowMs: nowMs, zone: SystemZone.shared),
            study: study,
            analysis: core.homeAnalysis(nowMs: nowMs, zone: SystemZone.shared, goalMin: Int32(goalMin), days: study.week, pace: study.pace)
        )
    }

    fileprivate static var nowMs: Int64 { Int64(Date.now.timeIntervalSince1970 * 1000) }
}

/// Lernzeit-Karte: 8 Wochen samt Landschaft und die Auswertung der letzten 4 Wochen.
struct StudyTime {
    static let days = 56, last = 55, month = 28

    let days: [StudyDayInfo]
    let land: [StudyLandDay]
    let month: StudySummary
    /// Lernzeit der laufenden Woche (Mo–So) in Minuten.
    let week: [Double]
    /// Minuten pro Tag im Schnitt der letzten 14 Tage.
    let pace: Double
    /// Lerntage in Folge.
    let streak: Int

    var weekMin: Double { week.reduce(0, +) }
    var todayMin: Double { days.last?.minutes ?? 0 }

    static func load(_ core: ImpalaCore) -> StudyTime {
        let time = LearningTime(core)
        let days = core.studyDays(nowMs: HomeData.nowMs, count: UInt32(Self.days), zone: SystemZone.shared)
        return StudyTime(
            days: days,
            land: studyLandscape(days: days),
            month: studySummary(days: days, from: UInt32(Self.days - Self.month), to: UInt32(last), streak: 0),
            week: time.week().map { Double($0) / 60 },
            pace: time.pace(),
            streak: time.streakDays()
        )
    }
}

/// Maße der Startseite (home.css): Sie füllt das Fenster, obere Reihe 60 %, untere 40 % der freien Höhe.
struct HomeMetrics {
    let compact: Bool
    /// Eine Spalte (Container-Query 700 px).
    let narrow: Bool
    /// Breite ohne Seitenränder.
    let width: CGFloat
    let height: CGFloat
    let margin: CGFloat
    let gap: CGFloat
    /// Spalten 1,55 : 1.
    let left: CGFloat
    let right: CGFloat
    let top: CGFloat
    let low: CGFloat

    init(size: CGSize, compact: Bool, pins: Bool, alert: Bool, analysis: Bool) {
        self.compact = compact
        narrow = size.width <= 700
        margin = narrow ? 20 : compact ? Space.s6 : 40
        gap = compact ? Space.s3 : Space.s4
        width = max(0, min(size.width, 1400) - 2 * margin)
        height = size.height
        left = narrow ? width : (width - gap) * 1.55 / 2.55
        right = narrow ? width : (width - gap) / 2.55
        let free = size.height - 200 - (pins ? 56 : 0) - (alert ? 56 : 0) - (analysis ? 48 + gap : 0)
        top = min(max(min(free * 0.6, size.width * 0.36), 208), 480)
        low = min(max(free * 0.4, 150), 320)
    }
}
