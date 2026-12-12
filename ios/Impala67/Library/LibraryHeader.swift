import SwiftUI

/// Filter-Chip mit Anzahl und optionalem Symbol wie `.lib-tab` + `.lib-tab-n`.
struct LibFilter: Identifiable {
    let id: String
    let label: String
    var icon: String? = nil
    let count: Int
}

/// Einheitliche Kopf- und Unterzeile für alle drei Bibliotheks-Ansichten (Notion, GoodNotes, Archiv).
/// Bleibt beim Tab-Wechsel exakt an derselben Stelle, nichts springt.
struct LibHeader<Left: View, Trailing: View>: View {
    @AppStorage("impala67LibMode") private var modeRaw = LibraryMode.notion.rawValue
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue
    @Binding var query: String
    let prompt: String
    let subCount: String
    let narrow: Bool
    let left: Left
    let trailing: Trailing

    private var isCompact: Bool { density == AppDensity.compact.rawValue }

    init(
        query: Binding<String>,
        prompt: String,
        subCount: String,
        narrow: Bool = false,
        @ViewBuilder left: () -> Left,
        @ViewBuilder trailing: () -> Trailing
    ) {
        _query = query
        self.prompt = prompt
        self.subCount = subCount
        self.narrow = narrow
        self.left = left()
        self.trailing = trailing()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: isCompact ? Space.s3 : Space.s4) {
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .center, spacing: Space.s5) {
                    headLeft
                    Spacer(minLength: Space.s3)
                    headTools(fullWidth: false)
                }
                .frame(minHeight: 40)

                VStack(alignment: .leading, spacing: Space.s3) {
                    headLeft
                    headTools(fullWidth: true)
                }
            }

            HStack(alignment: .center, spacing: Space.s4) {
                left
                Spacer(minLength: 0)
                if !subCount.isEmpty {
                    Text(subCount)
                        .font(.system(size: TextSize.sm).monospacedDigit())
                        .foregroundStyle(Impala.text2.opacity(0.72))
                        .lineLimit(1)
                        .contentTransition(.numericText())
                }
            }
            .frame(minHeight: 28)
        }
        .padding(.bottom, isCompact ? Space.s3 : Space.s5)
    }

    private var headLeft: some View {
        HStack(alignment: .center, spacing: isCompact ? Space.s4 : Space.s6) {
            Text("Bibliothek")
                .font(.system(size: TextSize.xl, weight: .bold))
                .tracking(-0.02 * TextSize.xl)
                .foregroundStyle(Impala.text)
                .fixedSize()
            modes
        }
    }

    private func headTools(fullWidth: Bool) -> some View {
        HStack(spacing: Space.s2) {
            LibSearchField(prompt: prompt, query: $query, compact: isCompact, fullWidth: fullWidth || narrow)
            trailing
        }
    }

    /// Ansichts-Umschalter (`.seg.lib-modes`): Notion | GoodNotes | Archiv.
    private var modes: some View {
        let outerRadius: CGFloat = isCompact ? 0 : Radius.sm
        let itemRadius: CGFloat = isCompact ? 0 : 8
        return HStack(spacing: 2) {
            ForEach(LibraryMode.allCases) { m in
                let active = modeRaw == m.rawValue
                Button {
                    withAnimation(.snappy) { modeRaw = m.rawValue }
                } label: {
                    HStack(spacing: 6) {
                        Icon(m.icon, size: 15)
                        Text(m.label).lineLimit(1)
                    }
                    .font(.system(size: TextSize.base, weight: .semibold))
                    .foregroundStyle(active ? Impala.text : Impala.text2)
                    .padding(.horizontal, 14)
                    .padding(.vertical, Space.s1)
                    .frame(minHeight: isCompact ? 28 : 32)
                    .background {
                        if active {
                            RoundedRectangle(cornerRadius: itemRadius, style: .continuous)
                                .fill(Impala.segOn)
                                .overlay(
                                    RoundedRectangle(cornerRadius: itemRadius, style: .continuous)
                                        .strokeBorder(Impala.edgeSoft, lineWidth: 1)
                                )
                                .shadow(color: .black.opacity(0.16), radius: 3, y: 1.5)
                        }
                    }
                    .contentShape(RoundedRectangle(cornerRadius: itemRadius, style: .continuous))
                }
                .buttonStyle(.plain)
                .hoverEffect(.highlight)
                .accessibilityAddTraits(active ? .isSelected : [])
            }
        }
        .padding(4)
        .background(Impala.surface, in: RoundedRectangle(cornerRadius: outerRadius, style: .continuous))
        .fixedSize()
        .sensoryFeedback(.selection, trigger: modeRaw)
    }
}

/// Ruhiges Suchfeld ohne Rahmen (`.lib-search`): Fläche `surface`, Fokus mit Fokusring.
private struct LibSearchField: View {
    let prompt: String
    @Binding var query: String
    let compact: Bool
    let fullWidth: Bool
    @FocusState private var focused: Bool
    @State private var hovered = false

    var body: some View {
        let radius: CGFloat = compact ? 0 : Radius.md
        let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
        HStack(spacing: Space.s2) {
            Icon("search", size: 15)
                .foregroundStyle(Impala.text2)
            TextField(prompt, text: $query)
                .font(.system(size: TextSize.base))
                .foregroundStyle(Impala.text)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .focused($focused)
            if !query.isEmpty {
                Button { query = "" } label: {
                    Icon("x", size: 12)
                        .foregroundStyle(Impala.text2)
                        .frame(width: 24, height: 24)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Suche leeren")
            }
        }
        .padding(.horizontal, Space.s3)
        .frame(maxWidth: fullWidth ? .infinity : 250)
        .frame(width: fullWidth ? nil : 250)
        .frame(height: compact ? 32 : 36)
        .background(focused || hovered ? Impala.surfaceHover : Impala.surface, in: shape)
        .overlay {
            if focused {
                shape.strokeBorder(Impala.accent.opacity(0.55), lineWidth: 2)
            }
        }
        .onHover { hovered = $0 }
        .animation(.snappy(duration: 0.16), value: focused)
    }
}

/// Quadratischer +-Knopf (`.lib-new-btn`, 36×36, `surface`, Icon `text2`).
struct LibNewButtonLabel: View {
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue
    @State private var hovered = false

    private var isCompact: Bool { density == AppDensity.compact.rawValue }

    var body: some View {
        let size: CGFloat = isCompact ? 32 : 36
        let radius: CGFloat = isCompact ? 0 : Radius.md
        Icon("plus", size: 16)
            .foregroundStyle(hovered ? Impala.text : Impala.text2)
            .frame(width: size, height: size)
            .background(hovered ? Impala.surfaceHover : Impala.surface, in: RoundedRectangle(cornerRadius: radius, style: .continuous))
            .contentShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
            .onHover { hovered = $0 }
            .hoverEffect(.highlight)
    }
}

/// Unsichtbarer Platzhalter gleicher Größe wie `LibNewButtonLabel`, damit die Suche im Archiv nicht springt.
struct LibNewPlaceholder: View {
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue

    var body: some View {
        let size: CGFloat = density == AppDensity.compact.rawValue ? 32 : 36
        Color.clear
            .frame(width: size, height: size)
            .accessibilityHidden(true)
    }
}

/// Leichte Filter-Chips (`.lib-tabs.seg > .lib-tab`) mit Zähler-Pille.
struct LibFilterChips: View {
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue
    let filters: [LibFilter]
    @Binding var selection: String

    private var isCompact: Bool { density == AppDensity.compact.rawValue }

    var body: some View {
        let chipRadius: CGFloat = isCompact ? 0 : 99
        let pillShape = RoundedRectangle(cornerRadius: chipRadius, style: .continuous)
        ScrollView(.horizontal) {
            HStack(spacing: 6) {
                ForEach(filters) { f in
                    let active = selection == f.id
                    Button {
                        withAnimation(.snappy) { selection = f.id }
                    } label: {
                        HStack(spacing: 6) {
                            if let icon = f.icon {
                                Icon(icon, size: 14)
                            }
                            Text(f.label)
                                .font(.system(size: TextSize.sm, weight: .semibold))
                            Text("\(f.count)")
                                .font(.system(size: TextSize.xxs, weight: .semibold).monospacedDigit())
                                .foregroundStyle(active ? Impala.accent : Impala.text2)
                                .padding(.horizontal, 7)
                                .padding(.vertical, 1)
                                .background(
                                    active ? Impala.accent.opacity(0.18) : Impala.surface,
                                    in: RoundedRectangle(cornerRadius: chipRadius, style: .continuous)
                                )
                        }
                        .foregroundStyle(active ? Impala.accent : Impala.text2)
                        .padding(.horizontal, Space.s3)
                        .frame(minHeight: isCompact ? 28 : 32)
                        .background(active ? Impala.activeTint : .clear, in: pillShape)
                        .overlay(
                            pillShape.strokeBorder(active ? Impala.accentBorder : Impala.edgeSoft, lineWidth: 1)
                        )
                        .contentShape(pillShape)
                    }
                    .buttonStyle(.plain)
                    .hoverEffect(.highlight)
                    .accessibilityAddTraits(active ? .isSelected : [])
                }
            }
        }
        .scrollIndicators(.hidden)
    }
}
