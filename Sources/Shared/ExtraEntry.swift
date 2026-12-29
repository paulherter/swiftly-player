import SwiftlyDesign
import SwiftUI
import JellyfinKit

/// The button around an extra's tile in the "Extras" row, on the movie page and under the series.
/// Tapping plays the extra like any other title: the same plan, Direct Play, never transcode.
struct ExtraEntry: View {
    let model: AppModel
    let extra: Item
    /// The core's picture and wording of this extra; `nil` keeps the title's own.
    var look: RustTileLook? = nil
    @Binding var prepares: Bool
    let missing: () -> Void
    let play: (PlayRequest) -> Void

    static let width = CGFloat(210)

    var body: some View {
        Button {
            Theme.jerk(.medium)
            PlayRequest.start(extra, model: model, prepares: $prepares,
                                  missing: missing, play: play)
        } label: {
            // The core words the runtime line; an extra without a runtime reports 0, not nothing, so the rule keeps
            // it from reading "0 min.".
            SwiftlyTile(mode: .landscape, size: AppTile.size, url: look?.image ?? model.imageURL(for: extra, maxHeight: 300),
                        title: look?.title ?? extra.name,
                        subtitle: look != nil ? look?.subtitle : runtimeLine(extra.runtimeSeconds),
                        width: Self.width, fixedLines: false)
        }
        .buttonStyle(Theme.PressButton())
        .disabled(prepares)
    }
}
