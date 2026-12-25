import SwiftUI

/// Raster einer Tabelle wie `.blk-table` (editor.css, `TableGrid.kt`): runder Rahmen und Kopfzeile in
/// Akzent-Tönung, feine Linien zwischen den Zellen, volle Breite. Gescrollt wird erst, wenn die
/// Mindestbreiten nicht mehr passen.
struct TableGrid<Cell: View>: View {
    let rowCount: Int
    let cols: Int
    @ViewBuilder let cell: (_ row: Int, _ col: Int) -> Cell
    @State private var room: CGFloat = 0
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue

    var body: some View {
        let compact = density == AppDensity.compact.rawValue
        let width = max(96, room / CGFloat(max(cols, 1)))
        let shape = RoundedRectangle(cornerRadius: Radius.md, style: .continuous)
        ScrollView(.horizontal, showsIndicators: false) {
            Grid(alignment: .topLeading, horizontalSpacing: 0, verticalSpacing: 0) {
                ForEach(0..<rowCount, id: \.self) { r in
                    GridRow {
                        ForEach(0..<cols, id: \.self) { c in
                            cell(r, c)
                                .padding(.horizontal, compact ? 10 : 14).padding(.vertical, compact ? 7 : 10)
                                .frame(width: width, alignment: .topLeading)
                                .frame(maxHeight: .infinity, alignment: .topLeading)
                                .overlay(alignment: .leading) { if c > 0 { Impala.edgeSoft.frame(width: 1) } }
                                .overlay(alignment: .bottom) { if r + 1 < rowCount { Impala.edgeSoft.frame(height: 1) } }
                                .background(r == 0 ? Impala.accent.opacity(0.13) : Color.clear)
                        }
                    }
                }
            }
            .clipShape(shape)
            .overlay(shape.strokeBorder(Impala.accent.opacity(0.3)))
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { room = $0 }
        .padding(.vertical, 6)
    }
}
