import JellyfinKit
import SwiftUI
import SwiftlyDesign

extension TileRequest {
    /// Asks before anything goes, with the same words as the bar on the downloads page.
    func askRemove(_ ids: [String], in management: DownloadManager) {
        removal = Removal(ids: ids, title: DeleteBar.title(Set(ids), in: management))
        removeSheetOpen = true
    }

    /// The answer "Entfernen": exactly the titles of the question go.
    func confirmRemove(in management: DownloadManager) {
        if let ids = removal?.ids { management.remove(ids) }
    }
}

/// **Shows what a tile menu ordered** (``TileRequest``): the load sheet, the question before a download goes, a message.
///
/// It lies over the root (`MainView`), over the profile and watchlist sheet (`PlaceStack`) and over every title cover: these
/// are presented above the root, and what only the root drew stayed unseen behind them until they were closed.
// lint-components: allow (host of the package's sheets and toast, no look of its own)
struct TileRequestLayer: View {
    let model: AppModel
    @State private var request = TileRequest.shared

    var body: some View {
        ZStack {
            if let job = request.load {
                LoadFlow(opened: $request.loadSheetOpen, model: model,
                          entries: [job.entries], title: job.title,
                          images: job.images, qualitySelect: true,
                          audioStreams: job.audioStreams)
            }
            SwiftlySheet(opened: $request.removeSheetOpen, title: request.removal?.title ?? "", actions: [
                TitleAction(symbol: "trash", text: "Entfernen", cautionary: true) {
                    request.confirmRemove(in: model.downloads)
                }
            ])
            if let message = request.message {
                SwiftlyToast(text: message) { request.message = nil }
            }
        }
    }
}
