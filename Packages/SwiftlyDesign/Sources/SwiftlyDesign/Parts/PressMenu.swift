import SwiftUI
#if os(iOS)
import UIKit
import UIKit.UIGestureRecognizerSubclass
#endif

// The long-press menu, one part for the Player and for Music: on iPhone and iPad the system's context menu with a
// preview (take Apple's own element on iOS; Android gets a sheet from below). Modes: the shape of the
// preview (`tile`, `wide`, `small`, `round`: the corner the lifted picture keeps), and where the preview comes from (the
// tile itself, or a view the caller gives, e.g. a title card or the album cover). The rows are a `ViewBuilder` of
// buttons or `SwiftlyMenuRowSpec`s.

/// The corner of the lifted preview, by what is pressed.
public enum SwiftlyPressMenuShape: Sendable {
    /// A poster, a cover, a still (`radius.tile`).
    case tile
    /// A wide card (`radius.tile-wide`).
    case wide
    /// A small thumb or a row's cover (`radius.tile-small`).
    case small
    /// A round cover (a profile picture, a person): the preview stays a circle (a capsule when the tile is not square).
    case round

    var radius: CGFloat {
        switch self {
        case .tile: SwiftlyTokens.Radius.tile
        case .wide: SwiftlyCorner.tileWide
        case .small, .round: SwiftlyCorner.tileSmall
        }
    }

    /// The outline the preview is cut to: the tile's own corner, never a rounded rectangle for a round cover.
    var outline: AnyShape {
        self == .round ? AnyShape(Capsule()) : AnyShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
    }
}

public enum SwiftlyPressMenuMetric {
    /// Space between the lifted preview and the box (Apple's 8 to 12 pt).
    public static var gap: CGFloat { SwiftlyTokens.Spacing.md }
}

/// **The lift after a hold is not a tap.** The system's context menu swallows that lift itself, so this never holds now;
/// the guards at the tap sites (navigation path, tiles, Music's rows) stay until those sites are next touched.
@MainActor public enum SwiftlyPressGate {
    public static var swallowsTap: Bool { false }
}

#if os(iOS)
/// Long press on the trigger opens the system's context menu. `contextMenu`'s closures are non-escaping and run on every
/// body pass of the trigger; only the views they return are built when the menu opens. A caller whose entries read
/// observable state returns a small `View` struct from the closure, so those reads happen in that struct's body.
struct SwiftlyPressMenu<Entries: View, Preview: View>: ViewModifier {
    let entries: () -> Entries
    let preview: (() -> Preview)?
    let shape: SwiftlyPressMenuShape

    /// The system's context menu ("bei iOS … direkt die Swift-Elemente nehmen"): its lift, dim, haptics
    /// and the closing before a row's action are Apple's. The lifted preview keeps the tile's corner.
    func body(content: Content) -> some View {
        let lifted = content.contentShape(.contextMenuPreview, shape.outline)
        if let preview {
            lifted.contextMenu(menuItems: { entries() }, preview: { preview() })
        } else {
            lifted.contextMenu { entries() }
        }
    }
}

#endif

extension View {
    /// **The long-press menu, picture mode**: the tile itself lifts with the system's menu under it.
    @ViewBuilder
    public func swiftlyPressMenu<Entries: View>(shape: SwiftlyPressMenuShape = .tile,
                                                @ViewBuilder entries: @escaping () -> Entries) -> some View {
        #if os(iOS)
        modifier(SwiftlyPressMenu<Entries, EmptyView>(entries: entries, preview: nil, shape: shape))
        #else
        contextMenu { entries() }
        #endif
    }

    /// **Rows mode** (Music): the rows as `.action` specs (and `.divider`); `run` gets the chosen row's id. `rows` runs only
    /// when a press begins, never on a body run.
    @ViewBuilder
    public func swiftlyPressMenu(shape: SwiftlyPressMenuShape = .tile, rows: @escaping () -> [SwiftlyMenuRowSpec],
                                 run: @escaping (String) -> Void) -> some View {
        swiftlyPressMenu(shape: shape) { SwiftlyPressRows(rows: rows, run: run) }
    }

    #if os(iOS)
    /// **Preview mode**: a view the caller gives (a title card, the album cover) is the lifted preview.
    @ViewBuilder
    public func swiftlyPressMenu<Entries: View, Preview: View>(shape: SwiftlyPressMenuShape = .tile,
                                                               @ViewBuilder entries: @escaping () -> Entries,
                                                               @ViewBuilder preview: @escaping () -> Preview) -> some View {
        modifier(SwiftlyPressMenu(entries: entries, preview: preview, shape: shape))
    }
    #endif
}

/// The rows of a rows-mode menu, asked for in a body of their own: that runs when the menu opens, not with every body of the
/// tile that carries it (a grid of covers builds eight tiles in one frame while it scrolls).
private struct SwiftlyPressRows: View {
    let rows: () -> [SwiftlyMenuRowSpec]
    let run: (String) -> Void

    var body: some View {
        ForEach(rows(), id: \.id) { row in
            switch row {
            case let .action(id, label, symbol, destructive):
                SwiftlyMenuEntry(Text(verbatim: label), symbol: symbol, destructive: destructive) { run(id) }
            case .divider:
                Divider()
            default:
                EmptyView()
            }
        }
    }
}
