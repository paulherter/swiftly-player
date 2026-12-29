import SwiftUI
import SwiftlyDesign
import SwiftlyCore

/// **The player's channel list: the design's side card (f-pl-list).**
/// Group chips on top, "back to the previous channel", then one row per channel: logo tile, "number · name", the running
/// programme with the time left. Every text and time comes from the core (`remainingText`, group titles, channel cards);
/// the shell only lays them out. OK on a row switches and closes; Menu closes without switching.
struct TVLiveChannelPane: View {
    let live: TVLiveModel
    /// Inside the player's full-screen sheet: the sheet brings glass, title and margins, so no card of its own.
    var sheet = false
    let onPick: (String) -> Void

    @FocusState private var focusedRow: String?
    /// The group chip holding focus. The focus engine does not leave the list upwards on its own (proven in the simulator), so
    /// Up from the first row and Down from a chip are moved here by hand.
    @FocusState private var focusedChip: String?
    private static let backID = "__previous__"

    var body: some View {
        let rows = Dictionary(live.channelRows.map { ($0.channel.id, $0) }, uniquingKeysWith: { a, _ in a })
        let playing = playingID
        let channels = live.menuChannels(group: live.activeGroup)
        let firstRow: String? = if let previous = live.previous(), previous.id != playing { Self.backID } else { channels.first?.id }
        VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
            chips(firstRow: firstRow)
            ScrollViewReader { proxy in
                ScrollView(.vertical, showsIndicators: false) {
                    LazyVStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                        if let previous = live.previous(), previous.id != playing { backRow(previous, rows[previous.id]) }
                        ForEach(channels, id: \.id) { channel in
                            channelRow(channel, rows[channel.id], current: channel.id == playing)
                        }
                    }
                    .scrollTargetLayout()
                    .padding(.vertical, SwiftlyTokens.TV.Spacing.xs)
                }
                .onScrollTargetVisibilityChange(idType: String.self) { live.visibleChannelRows($0) }
                .onAppear { if let playing { proxy.scrollTo(playing, anchor: .center) } }
            }
        }
        .focusSection()
        .modifier(CardFrame(sheet: sheet, room: sheetRoom))
        .onMoveCommand { direction in
            if direction == .up, let row = focusedRow, row == firstRow, let chip = live.activeGroup as String? { focusedChip = chip }
            else if direction == .down, focusedChip != nil, let firstRow { focusedRow = firstRow }
        }
        .onAppear { Task { @MainActor in focusedRow = playing } }
    }

    @Environment(\.swiftlyMenuMaxHeight) private var menuMaxHeight
    @Environment(\.swiftlyMenuBottomInset) private var menuBottomInset
    private var sheetRoom: CGFloat { max(0, menuMaxHeight - menuBottomInset) }

    private var playingID: String? { if case .playing(let id, _) = live.phase { id } else { nil } }

    private func chips(firstRow: String?) -> some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                ForEach(live.groups, id: \.id) { group in
                    Button { live.group(group.id) } label: { Text(group.title) }
                        .buttonStyle(.tvChip(selected: live.activeGroup == group.id))
                        .focused($focusedChip, equals: group.id)
                }
            }
            .padding(.horizontal, SwiftlyTokens.TV.Spacing.xs).padding(.vertical, SwiftlyTokens.TV.Spacing.xs)
        }
    }

    private func backRow(_ channel: LiveChannelCard, _ row: LiveChannelRow?) -> some View {
        Button { onPick(channel.id) } label: {
            HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                Image(icon: "clock.arrow.circlepath", size: 30).font(.system(size: SwiftlyTokens.TV.Metrics.body))  // lint-components: allow tv type role pending (Design)
                    .frame(width: 120, height: 68).tvRowInk(Theme.fontQuiet, quiet: true)
                VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                    Text("Zurück zu \(channel.name)").font(Theme.tile).fontWeight(.semibold).lineLimit(1)
                    if let line = detail(row, current: false) {
                        EntryDetail(text: line, accent: false)
                    }
                }
                Spacer(minLength: 0)
            }
        }
        .buttonStyle(ChannelRowStyle())
        .focused($focusedRow, equals: Self.backID)
        .id(Self.backID)
    }

    private func channelRow(_ channel: LiveChannelCard, _ row: LiveChannelRow?, current: Bool) -> some View {
        Button { onPick(channel.id) } label: {
            HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                LogoMark(channel: channel)
                VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                    Text("\(channel.number) · \(channel.name)").font(Theme.tile).fontWeight(.semibold).lineLimit(1)
                    if let line = detail(row, current: current) {
                        EntryDetail(text: line, accent: current)
                    }
                }
                Spacer(minLength: 0)
            }
        }
        .buttonStyle(ChannelRowStyle())
        .focused($focusedRow, equals: channel.id)
        .id(channel.id)
    }

    /// "Siehst du gerade · Title · 20:15\u{2013}21:45 · noch 55 Min." Every time text comes from the core's programme detail
    /// (`timeRange`, `remainingInline`); without a detail for the row it falls back to the row's `remainingText`.
    private func detail(_ row: LiveChannelRow?, current: Bool) -> String? {
        guard let row, let title = row.now?.title else { return String(localized: "Keine Programmdaten") }
        var time: [String] = []
        if let index = live.rowIndex(of: row.channel.id), let now = live.window?.window.now,
           let cell = live.cellAt(row: index, at: Int64(now)), let d = live.detail(row: index, cell: cell) {
            time = [d.timeRange, d.remainingInline].compactMap { $0 }
        } else if let rest = row.remainingText { time = [rest] }
        return ([current ? String(localized: "Siehst du gerade") : nil, title] + time).compactMap { $0 }.joined(separator: " \u{00B7} ")
    }
}

private struct LogoMark: View {
    let channel: LiveChannelCard
    var body: some View {
        ZStack {
            Color(hue: Double(channel.hue) / 360, saturation: 0.35, brightness: 0.35)  // lint-components: allow tv colour without token pending (Design)
            if let logo = channel.logo, let url = URL(string: logo.url) {
                NetworkImage(url: url, art: .fit).arrivesStill().padding(SwiftlyTokens.TV.Spacing.xs)
            } else {
                Text(channel.name).font(.app(size: SwiftlyPending.tvChannelName.size, weight: .semibold)).foregroundStyle(Theme.fontQuiet)
                    .multilineTextAlignment(.center).lineLimit(2).minimumScaleFactor(0.8).padding(.horizontal, SwiftlyTokens.TV.Spacing.xs)
            }
        }
        .frame(width: 120, height: 68)
        .clipShape(RoundedRectangle(cornerRadius: Theme.cornerSmall, style: .continuous))
    }
}

/// The programme line of a row: quiet (accent for the channel on air), dark on the white focus plate.
private struct EntryDetail: View {
    let text: String
    let accent: Bool
    @Environment(\.isFocused) private var focus
    var body: some View {
        Text(text).font(Theme.small).lineLimit(1)
            .foregroundStyle(focus ? Color.black.opacity(accent ? 0.8 : 0.6) : (accent ? Theme.accent : Theme.fontVeryQuiet))
    }
}

/// Row focus: the calm focus surface only, no magnification (a full-width row would bleed; focus moves are frequent, so short).
private struct ChannelRowStyle: ButtonStyle {  // lint-components: allow tv focus style, package tv mode pending
    func makeBody(configuration: Configuration) -> some View {
        EntryBody(configuration: configuration)
    }
    private struct EntryBody: View {
        let configuration: ButtonStyleConfiguration
        @Environment(\.isFocused) private var focus
        var body: some View {
            configuration.label
                .foregroundStyle(focus ? SwiftlyTokens.Colors.baseBlack.color : Theme.font)
                .padding(.vertical, SwiftlyTokens.TV.Spacing.xs).padding(.leading, SwiftlyTokens.TV.Spacing.xs).padding(.trailing, SwiftlyTokens.TV.Spacing.md)
                .background(focus ? Theme.focusWhite : Color.clear, in: RoundedRectangle(cornerRadius: Theme.corner, style: .continuous))
                .animation(Theme.focusAnimation, value: focus)
        }
    }
}

/// The side card's own frame, or, in the sheet, the list as wide as the rows read well and as tall as the sheet's room.
private struct CardFrame: ViewModifier {
    let sheet: Bool
    let room: CGFloat
    func body(content: Content) -> some View {
        if sheet {
            content
                .frame(width: 860, alignment: .topLeading)
                .frame(maxWidth: .infinity, alignment: .leading)
                .frame(height: room, alignment: .top)
        } else {
            content
                .padding(SwiftlyTokens.TV.Spacing.xs)
                .frame(width: 860)
                .frame(maxHeight: 1080 - 2 * Theme.edgeTop, alignment: .top)
                .fixedSize(horizontal: false, vertical: true)
                .background(Theme.area.opacity(0.96), in: RoundedRectangle(cornerRadius: Theme.cornerArea, style: .continuous))
                .shadow(color: .black.opacity(0.5), radius: 40, y: 16)
        }
    }
}
