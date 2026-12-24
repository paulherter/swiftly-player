import JellyfinKit
import SwiftUI

/// `AsyncImage` for an address that may stand without its token (`HeldPicture`): the real one is asked for at the fetch.
struct SettledImage<Content: View>: View {
    let url: URL
    @ViewBuilder let content: (Image) -> Content
    @State private var real: URL?
    /// The fetch got no answer: it runs once more when the server is back (``ServerReturn``, F-355), like every other picture.
    @State private var miss = PictureMiss()
    @State private var round: Int
    @State private var tries = 0

    private struct Ask: Equatable { let url: URL; let tries: Int }

    init(url: URL, @ViewBuilder content: @escaping (Image) -> Content) {
        self.url = url
        self.content = content
        _real = State(initialValue: HeldPicture.isHeld(url) ? nil : url)
        _round = State(initialValue: ServerReturn.shared.round)
    }

    var body: some View {
        AsyncImage(url: real) { phase in
            Group {
                if let image = phase.image { content(image) } else { Color.clear }
            }
            // No connection only: an answer without a picture (404) is no `URLError` and stays as it is.
            .onChange(of: (phase.error as? URLError).map { $0.code != .cancelled } ?? false, initial: true) { _, lost in
                if lost { miss = PictureMiss(in: round) }
            }
        }
        .id(tries)
        .task(id: Ask(url: url, tries: tries)) {
            real = try? await HeldPicture.real(url)
            if real == nil, !Task.isCancelled { miss = PictureMiss(in: round) }
        }
        .onChange(of: miss.isDue(ServerReturn.shared.round)) { _, due in
            guard due else { return }
            miss = PictureMiss()
            round = ServerReturn.shared.round
            tries += 1
        }
    }
}
