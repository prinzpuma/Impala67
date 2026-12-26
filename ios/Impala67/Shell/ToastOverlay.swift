import Foundation
import SwiftUI

/// App-weite kurze Meldung unten (wie `toast` der PWA, `shell.toasts`).
struct AppToast: Identifiable, Equatable {
    enum Style: Equatable, Sendable {
        case info, success, warn, error

        var color: Color {
            switch self {
            case .info: Impala.text2
            case .success: Impala.success
            case .warn: Impala.warn
            case .error: Impala.danger
            }
        }
    }

    let id: UUID
    let text: String
    let style: Style
    let actionLabel: String?
    let action: (@MainActor () -> Void)?

    init(
        id: UUID = UUID(),
        text: String,
        style: Style = .info,
        actionLabel: String? = nil,
        action: (@MainActor () -> Void)? = nil
    ) {
        self.id = id
        self.text = text
        self.style = style
        self.actionLabel = actionLabel
        self.action = action
    }

    static func == (lhs: AppToast, rhs: AppToast) -> Bool {
        lhs.id == rhs.id
            && lhs.text == rhs.text
            && lhs.style == rhs.style
            && lhs.actionLabel == rhs.actionLabel
    }
}

/// Schwebendes Toast-Banner unten in der Shell, optional mit Aktionsknopf (z. B. „Rückgängig“).
// funktion: shell.toasts
struct ToastBanner: View {
    let toast: AppToast
    let onDismiss: @MainActor () -> Void

    private var hasAction: Bool {
        toast.actionLabel != nil && toast.action != nil
    }

    private var actionTint: Color {
        toast.style == .info ? Impala.accent : toast.style.color
    }

    private var strokeColor: Color {
        toast.style.color.opacity(toast.style == .info ? 0.25 : 0.55)
    }

    private var accessibilityText: String {
        switch toast.style {
        case .info: toast.text
        case .success: "Erfolg: \(toast.text)"
        case .warn: "Warnung: \(toast.text)"
        case .error: "Fehler: \(toast.text)"
        }
    }

    var body: some View {
        HStack(spacing: Space.s2 + 2) {
            Circle()
                .fill(toast.style.color)
                .frame(width: 7, height: 7)
                .accessibilityHidden(true)

            Text(toast.text)
                .font(.system(size: TextSize.base))
                .foregroundStyle(Impala.text)
                .lineLimit(3)
                .multilineTextAlignment(.leading)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityLabel(accessibilityText)

            if let actionLabel = toast.actionLabel, let action = toast.action {
                Button {
                    action()
                    onDismiss()
                } label: {
                    Text(actionLabel)
                        .font(.system(size: TextSize.sm, weight: .semibold))
                        .foregroundStyle(actionTint)
                        .fixedSize()
                        .padding(.horizontal, Space.s2 + 2)
                        .padding(.vertical, Space.s1 + 1)
                        .background(actionTint.opacity(0.14), in: Capsule())
                }
                .pressable()
            }
        }
        .padding(.leading, Space.s4)
        .padding(.trailing, hasAction ? Space.s2 : Space.s4)
        .padding(.vertical, hasAction ? Space.s2 : 10)
        .frame(maxWidth: 520)
        .background(Impala.surface, in: Capsule())
        .impalaGlass(interactive: hasAction)
        .overlay {
            Capsule()
                .stroke(strokeColor, lineWidth: 1)
                .allowsHitTesting(false)
        }
        .shadow(color: .black.opacity(0.12), radius: 12, y: 4)
        .accessibilityElement(children: hasAction ? .contain : .combine)
    }
}
