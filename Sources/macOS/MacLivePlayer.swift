import SwiftUI
import AppKit
import SwiftlyCore
import SwiftlyDesign

// The Live TV player on the Mac: the picture, a title block, a glass capsule, no timeline.
// Everything shown (title, remaining time, failure text, track rows) comes from the core; keys and clicks only send intents.

private struct MacLiveSurface: NSViewRepresentable {
    let view: VLCPlayerView
    func makeNSView(context: Context) -> VLCPlayerView { view }
    func updateNSView(_ view: VLCPlayerView, context: Context) {}
}

struct MacLivePlayer: View {
    let model: LiveTvModel
    @FocusState private var focused: Bool

    private var dimmed: Bool {
        switch model.phase { case .selecting, .opening, .retuning, .failed: true; default: false }
    }
    private var current: LiveChannelRow? { model.tunedId.flatMap { model.row(of: $0) } }

    var body: some View {
        ZStack {
            Color.black
            MacLiveSurface(view: model.surface).opacity(dimmed ? 0.35 : 1)
            overlay
        }
        .focusable()
        .focusEffectDisabled()
        .focused($focused)
        .onAppear { focused = true; model.vm.sendSession(intent: .visible(on: true)) }
        .onDisappear { model.vm.sendSession(intent: .visible(on: false)) }
        .onKeyPress(.upArrow) { model.zap(up: true); return .handled }
        .onKeyPress(.downArrow) { model.zap(up: false); return .handled }
        .onKeyPress(.delete) { model.goPrevious(); return .handled }
        .onKeyPress(.escape) { model.stop(); return .handled }
        .onKeyPress(characters: CharacterSet(charactersIn: "lL")) { _ in model.listOpen.toggle(); return .handled }
        .onKeyPress(characters: .decimalDigits) { press in
            if let d = press.characters.first?.wholeNumberValue { model.digit(UInt8(d)); return .handled }
            return .ignored
        }
        .onKeyPress(characters: CharacterSet(charactersIn: ".,")) { _ in model.separator(); return .handled }
        .preferredColorScheme(.dark)
        .accessibilityIdentifier("live-player")
    }

    private var overlay: some View {
        VStack(alignment: .leading, spacing: 0) {
            topBar
            Spacer()
            switch model.phase {
            case .failed(_, let failure): failureCard(failure)
            case .opening, .selecting, .retuning: ProgressView().controlSize(.large).frame(maxWidth: .infinity)
            default: if model.waitingForPicture { ProgressView().controlSize(.large).frame(maxWidth: .infinity) }
            }
            Spacer()
            liveRow
            HStack(alignment: .bottom) {
                if !model.entry.digits.isEmpty {
                    Text([model.entry.digits, model.entry.candidate?.name].compactMap { $0 }.joined(separator: "  "))
                        .font(.swiftly(SwiftlyTokens.TypeScale.headingSectionSmall)).padding(.horizontal, SwiftlyTokens.Spacing.lg).padding(.vertical, SwiftlyTokens.Spacing.sm)
                        .swiftlyGlass(.knopf, in: Capsule())
                }
                Spacer()
                if let previous = model.previous(), model.tunedId != previous.id {
                    Button { model.goPrevious() } label: {
                        Text(String(localized: "Zurück zu \(previous.name)")).font(.swiftly(SwiftlyTokens.TypeScale.labelActionSmall))
                            .padding(.horizontal, SwiftlyTokens.Spacing.md).padding(.vertical, SwiftlyTokens.Spacing.sm).swiftlyGlass(.knopf, in: Capsule())
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .foregroundStyle(.white)
        .padding(SwiftlyTokens.Spacing.xl)
    }

    private var topBar: some View {
        HStack(alignment: .top) {
            VStack(alignment: .leading, spacing: 0) {
                if let row = current {
                    Text(row.now?.title ?? row.channel.name).font(.swiftly(SwiftlyTokens.TypeScale.headingRail)).lineLimit(1)
                    Text([row.channel.number + " " + row.channel.name, row.remainingText].compactMap { $0 }.joined(separator: " \u{00B7} "))
                        .font(.swiftly(SwiftlyTokens.TypeScale.bodySmall)).foregroundStyle(.white.opacity(0.7)).lineLimit(1)
                }
            }
            Spacer(minLength: 8)
            // The shared player rail: the glass capsule with its glyphs and the X, as in the video player.
            SwiftlyPlayerRail(close: SwiftlyPlayerCloseButton(label: Text("Schließen"), icon: { Image(icon: $0, size: $1) },
                                                             action: { model.stop() })) {
                SwiftlyPlayerGlyphButton(symbol: "list.bullet", label: Text("Sender"), form: .half, open: model.listOpen,
                                         icon: { Image(icon: $0, size: $1) }, action: { model.listOpen.toggle() })
                    .help(String(localized: "Sender"))
                    .popover(isPresented: Binding(get: { model.listOpen }, set: { model.listOpen = $0 }), arrowEdge: .bottom) { channelList }
                trackMenu
                    .frame(width: SwiftlyPlayerTheme.capsuleHalfWidth, height: SwiftlyTokens.Size.playerGlass)
            }
            .appParts()
            .fixedSize()
        }
    }

    /// The programme's range, how far it is and when it ends: the shared live row, no timeline to grab.
    @ViewBuilder private var liveRow: some View {
        if let row = current, row.now != nil {
            SwiftlyPlayerLiveRow(start: row.now.map { Self.clock($0.start) } ?? "",
                                 share: Double(min(max(row.progress ?? 0, 0), 1)),
                                 end: row.now.map { Text("Endet um \(Self.clock($0.end))") },
                                 after: row.afterText, barHeight: SwiftlyTokens.Size.controlHeight,
                                 spoken: row.remainingText ?? "")
                .appParts()
        }
    }

    private static func clock(_ utcMs: Int64) -> String {
        AppClock.text(Date(timeIntervalSince1970: Double(utcMs) / 1000))
    }

    private var trackMenu: some View {
        let tracks = model.player.tracks
        return SwiftlyPopupMenu {
            Section(String(localized: "Ton")) {
                ForEach(tracks.audio, id: \.index) { row in
                    Button { model.vm.changeTracks(audio: row.index, subtitle: nil) } label: {
                        Label(row.label, systemImage: row.selected ? "checkmark" : "")
                    }
                }
            }
            Section(String(localized: "Untertitel")) {
                Button { model.vm.changeTracks(audio: nil, subtitle: -1) } label: {
                    Label(String(localized: "Aus"), systemImage: tracks.subtitlesOff ? "checkmark" : "")
                }
                ForEach(tracks.subtitles, id: \.index) { row in
                    Button { model.vm.changeTracks(audio: nil, subtitle: row.index) } label: {
                        Label(row.label, systemImage: row.selected ? "checkmark" : "")
                    }
                }
            }
        } label: { Image(icon: "captions.bubble", size: SwiftlyPlayerTheme.capsuleGlyph).foregroundStyle(SwiftlyTokens.Colors.textPrimary.color) }
        .menuStyle(.borderlessButton).menuIndicator(.hidden).fixedSize()
        .accessibilityLabel(String(localized: "Ton und Untertitel")).help(String(localized: "Ton und Untertitel"))
    }

    private func failureCard(_ failure: LiveTuneFailure) -> some View {
        let text = model.failureText(failure)
        return VStack(spacing: SwiftlyTokens.Spacing.md) {
            Text(text.text).font(.swiftly(SwiftlyTokens.TypeScale.headingCategory)).multilineTextAlignment(.center)
            if let detail = text.detail { Text(detail).font(.swiftly(SwiftlyTokens.TypeScale.bodySmall)).foregroundStyle(.white.opacity(0.7)) }
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                Button(String(localized: "Erneut versuchen")) { model.retry() }.buttonStyle(.primary())
                if case .tunerBusy(_, let canEnd) = failure, canEnd, let other = model.busy?.candidates.first {
                    Button(String(localized: "Anderen Stream beenden")) { model.endOtherSession(other.sessionId) }
                        .buttonStyle(.secondary())
                }
            }
        }
        .padding(SwiftlyTokens.Spacing.page).frame(maxWidth: 420)
        .swiftlyGlass(.menue, in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.menu)).frame(maxWidth: .infinity)
    }

    private var channelList: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                ForEach(model.menuChannels(), id: \.id) { channel in
                    Button { model.tune(channel.id); model.listOpen = false } label: {
                        HStack(spacing: SwiftlyTokens.Spacing.sm) {
                            Text(channel.number).foregroundStyle(.secondary).monospacedDigit().frame(minWidth: 36, alignment: .trailing)
                            Text(channel.name).lineLimit(1)
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, SwiftlyTokens.Spacing.md).padding(.vertical, SwiftlyTokens.Spacing.sm).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .frame(width: 280, height: 320)
    }
}

/// Home row "Läuft gerade": what airs now on the channels, with "Weiter auf <letzter Sender>" in front.
struct MacLiveNowShelf: View {
    let model: LiveTvModel
    var body: some View {
        if !model.onNow.isEmpty || model.lastChannel != nil {
            Rail(title: "Läuft gerade", landscape: true) {
                HStack(spacing: SwiftlyTokens.Spacing.md) {
                    if let last = model.lastChannel {
                        card(title: String(localized: "Weiter auf \(last.name)"), sub: last.number, channel: last)
                    }
                    ForEach(model.onNow, id: \.channel.id) { item in
                        card(title: item.program.title, sub: model.row(of: item.channel.id)?.remainingText ?? item.channel.name,
                             channel: item.channel)
                    }
                }
            }
        }
    }
    private func card(title: String, sub: String, channel: LiveChannelCard) -> some View {
        Button { model.tune(channel.id) } label: {
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
                MacLiveLogo(channel: channel, width: Theme.landscapeWidth, height: Theme.landscapeHeight - 0)
                Text(title).font(.swiftly(SwiftlyTokens.TypeScale.labelActionSmall)).foregroundStyle(Theme.font).lineLimit(1)
                Text(sub).font(.swiftly(SwiftlyTokens.TypeScale.captionSmall)).foregroundStyle(Theme.fontQuiet).lineLimit(1)
            }
            .frame(width: Theme.landscapeWidth, alignment: .leading)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(title), \(sub)")
    }
}
