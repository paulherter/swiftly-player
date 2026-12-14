import SwiftUI
import SwiftlyDesign
import SwiftlyCore

/// The Live TV model and the "open the live player" action, handed down from the frame to the Home page.
private struct LiveTvKey: EnvironmentKey { static let defaultValue: TVLiveModel? = nil }
private struct LiveTuneKey: EnvironmentKey { static let defaultValue: @MainActor @Sendable () -> Void = {} }

extension EnvironmentValues {
    var liveTv: TVLiveModel? {
        get { self[LiveTvKey.self] }
        set { self[LiveTvKey.self] = newValue }
    }
    var liveTune: @MainActor @Sendable () -> Void {
        get { self[LiveTuneKey.self] }
        set { self[LiveTuneKey.self] = newValue }
    }
}

/// **Home: "Läuft gerade", with "Weiter auf <last channel>" first.** Everything shown comes from the core
/// (`on_now`, `last_channel`); a press tunes and opens the live player.
struct TVLiveOnNowRail: View {
    @Environment(\.liveTv) private var live
    @Environment(\.liveTune) private var tune

    var body: some View {
        Group { rail }
            // Outside the condition: the list loads first, then there is something to show.
            // `live` is made after the first frame (MainView), so the task restarts when it arrives.
            .task(id: live.map(ObjectIdentifier.init)) { live?.startObserving(); live?.open() }
    }

    @ViewBuilder
    private var rail: some View {
        if let live, live.showsTab, !live.onNow.isEmpty || live.lastChannel != nil {
            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.sm) {
                RailTitle(text: "Läuft gerade")
                    .padding(.horizontal, Theme.edgePage)
                ScrollView(.horizontal, showsIndicators: false) {
                    LazyHStack(spacing: Theme.gridColumn) {
                        if let last = live.lastChannel {
                            card(title: String(localized: "Weiter auf \(last.name)"), meta: "\(last.number)", logo: last.logo?.url) {
                                live.select(last.id); tune()
                            }
                        }
                        ForEach(live.onNow, id: \.channel.id) { item in
                            card(title: item.program.title, meta: "\(item.channel.number)  \(item.channel.name)",
                                 logo: item.channel.logo?.url, progress: item.progress) {
                                live.select(item.channel.id); tune()
                            }
                            .accessibilityLabel(item.label)
                        }
                    }
                    .padding(.horizontal, Theme.edgePage)
                    .padding(.vertical, SwiftlyTokens.TV.Spacing.md)
                }
            }
        }
    }

    private func card(title: String, meta: String, logo: String?, progress: Float? = nil, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                if let logo, let url = URL(string: logo) {
                    AsyncImage(url: url) { $0.resizable().scaledToFit() } placeholder: { Color.clear }
                        .frame(height: 56, alignment: .leading)
                }
                Spacer(minLength: 0)
                Text(title).font(Theme.tile).lineLimit(2)
                Text(meta).font(Theme.small).opacity(0.7).lineLimit(1)
            }
            .padding(SwiftlyTokens.TV.Spacing.sm)
            .frame(width: Theme.landscapeWidth, height: Theme.landscapeHeight, alignment: .leading)
        }
        .buttonStyle(.tvRow())
    }
}
