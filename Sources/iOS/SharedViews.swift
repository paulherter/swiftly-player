import SwiftlyDesign
import JellyfinKit
import SwiftUI

// MARK: - In the player

/// "Movie night - with Anna and Ben" under the title, where year and
/// runtime normally are. The name carries the accent: being in a group
/// is a state.
struct GroupsLine: View {
    let name: String
    let withWhom: String
    let size: CGFloat

    var body: some View {
        HStack(spacing: SwiftlyTokens.Spacing.xs) {
            Image(icon: "person.2.fill", size: size + 1)
                .font(.app(size: size + 1))
                .foregroundStyle(Theme.accent)
            // Name and participants come from the server, verbatim.
            Text(verbatim: name)
                .fontWeight(.semibold)
                .foregroundStyle(Theme.accent)
            Text(verbatim: "· \(withWhom)")
        }
        .font(.app(size: size))
        .accessibilityElement(children: .combine)
    }
}

/// Briefly at the top of the picture: who joined, who left, why the film stopped.
struct GroupsEvent: View {
    let symbol: String
    let text: String

    var body: some View {
        HStack(spacing: SwiftlyTokens.Spacing.railTitle) {
            Image(icon: symbol, size: 15)
                .font(.swiftlyFixed(SwiftlyTokens.TypeScale.labelLink))
                .foregroundStyle(Theme.accent)
            Text(verbatim: text)
                .font(Theme.body)
                .foregroundStyle(Theme.font)
                .lineLimit(1)
        }
        .padding(.horizontal, SwiftlyTokens.Spacing.lg)
        .frame(minHeight: SwiftlyTokens.Size.controlHeight)
        .background(Theme.area, in: Capsule())
        .accessibilityElement(children: .combine)
    }
}

// MARK: - The badge at the top

/// **One badge for everything playing elsewhere**.
///
/// Same spot as "Continue watching here": left of watchlist and profile.
/// If something plays elsewhere **and** there is a group, a counter sits on
/// it and a tap opens a sheet with both - not two icons side by side that
/// would shift watchlist and profile.
struct OfferingBadge: View {
    let takeover: TakeoverModel?
    /// Spacing below - only if the badge exists.
    var bottom: CGFloat = 0
    @State private var gemeinsam = SharedModel.shared
    /// Where the icon sits on screen - the picker grows from there.
    @State private var frameRect: CGRect = .zero
    /// Only for where the counter sits: the slot itself comes from `headerSlot`.
    @Environment(\.compactHeaderRow) private var compact

    private var groups: [SharedGroup] {
        gemeinsam.badgeGroups
    }
    @Environment(\.wide) private var wide
    /// On the phone what plays elsewhere is the mini player above the tab bar (`ElsewhereMini`), not this badge.
    private var continueWatching: [RemoteSession] { wide ? (takeover?.offerings ?? []) : [] }

    /// How many entries the sheet would have.
    var count: Int { continueWatching.count + groups.count }

    var body: some View {
        if count > 0 {
            Button(action: tapOn) {
                // Filled and at the header's symbol size, like heart and watchlist next to it
                // (the outline laptop at 20 pt did not belong there).
                headerSymbol
                    .font(.app(size: Theme.actionSymbol))
                    .foregroundStyle(Theme.accent)
                    .headerSlot(width: glyphWidth)
                    .overlay(alignment: .topTrailing) {
                        if count > 1 {
                            AppParts.counter(count)
                                .offset(x: compact ? SwiftlyPending.badgeCounterOffset.compact : SwiftlyPending.badgeCounterOffset.wide,
                                        y: SwiftlyPending.badgeCounterOffset.down)
                        }
                    }
            }
            .buttonStyle(Theme.PressButton())
            .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { frameRect = $0 }
            .accessibilityLabel(label)
            .accessibilityValue(Text(verbatim: value))
            .padding(.bottom, bottom)
            .transition(.opacity.combined(with: .scale(scale: SwiftlyPending.badgeAppearScale, anchor: .trailing)))
        }
    }

    private var symbol: String {
        if let first = continueWatching.first { return first.devicesCharacter }
        return "person.2.fill"
    }

    /// Our filled Lucide device symbols (`Icons.xcassets`); people stay as before.
    @ViewBuilder private var headerSymbol: some View {
        switch symbol {
        case "laptopcomputer": Image("icon.monitor.fill")
        case "iphone":         Image("icon.device-mobile.fill")
        case "ipad":           Image("icon.device-tablet.fill")
        case "tv", "play.tv":  Image("icon.television-simple.fill")
        default:               Image(icon: symbol, size: Theme.actionSymbol)
        }
    }

    /// Visible width of the glyph at 22 pt, so the header gap is the visible gap.
    private var glyphWidth: CGFloat {
        switch symbol {
        case "laptopcomputer", "tv", "play.tv": return 20
        case "iphone": return 14
        case "ipad": return 17
        default: return 22
        }
    }

    private var label: Text {
        if count > 1 { return Text("Läuft gerade") }
        return continueWatching.isEmpty ? Text("Gemeinsam schauen") : Text("Hier weiterschauen")
    }

    private var value: String {
        (continueWatching.map(\.titleLine) + groups.map(\.name)).joined(separator: ", ")
    }

    private func tapOn() {
        BadgeOrigin.point = CGPoint(x: frameRect.midX, y: frameRect.midY)
        if groups.isEmpty {
            takeover?.tapped = true
        } else if continueWatching.isEmpty, groups.count == 1, let g = groups.first {
            gemeinsam.sheet = .join(g)
        } else {
            gemeinsam.sheet = .pick
        }
    }
}

// MARK: - Sheets

/// The sheets "Watch together", "Join" and the picker, and the strip after
/// leaving. Attached in ``MainView`` above everything, because every root
/// page and detail page can open them.
struct SharedFlows: View {
    let takeover: [RemoteSession]
    let continueWatching: (RemoteSession) -> Void

    @State private var gemeinsam = SharedModel.shared

    /// **What the sheet shows stays in the tree - even closed, and even before it
    /// opens.** If the content hung directly on `sheet`, it was created at
    /// the same moment the sheet opened: newly inserted views sit at their final
    /// position at once and do not follow the sheet's animated offset - text and
    /// button were there and the sheet arrived underneath. Now the content comes
    /// first and the sheet opens one beat later (the create sheet does the same).
    @State private var joinGroup: SharedGroup?
    @State private var joinOn = false

    var body: some View {
        ZStack {
            // The create sheet of the pages; the player hosts its own (`SharedModel.SheetStage`).
            SharedCreateSheet(stage: .pages)
            Color.clear
                .allowsHitTesting(false)
                .swiftlySheet(opened: joinOpen) { join }
            // **The picker is a card from the badge**, not a bottom sheet
            // (`experiment-glas` attempt) - like "Where to continue?" in `MainView`.
            if selectionOpen {
                TakeoverSelection.scrim { gemeinsam.sheet = nil }
                    .transition(.opacity)
                VStack(spacing: 0) { pick }
                    .padding(.top, SwiftlyTokens.Spacing.lg)
                    .background(Theme.area,
                                in: RoundedRectangle(cornerRadius: Theme.cornerArea, style: .continuous))
                    .frame(maxWidth: SwiftlyTokens.Size.formWidth)
                    .padding(.horizontal, SwiftlyTokens.Spacing.xl)
                    .accessibilityAction(.escape) { gemeinsam.sheet = nil }
                    .transition(.outPoint(BadgeOrigin.point))
            }

            if let alt = gemeinsam.lastLeave {
                ReturnPathStrip(name: alt) { gemeinsam.againJoin() }
                    .transition(.opacity)
            } else if let error = gemeinsam.error, !gemeinsam.inPlayer {
                // In the player it shows the strip itself.
                SwiftlyToast(text: error) { gemeinsam.error = nil }
            }
        }
        .animation(selectionOpen ? Theme.spring : (Theme.motionReduced ? Theme.fadeReduced : SwiftlyMotion.sheetExit), value: selectionOpen)
        .animation(Theme.reveal, value: gemeinsam.lastLeave)
        .animation(Theme.reveal, value: gemeinsam.error)
        .onChange(of: gemeinsam.sheet) { _, new in
            guard case let .join(g)? = new else {
                joinOn = false
                return
            }
            joinGroup = g
            Task { @MainActor in
                try? await Task.sleep(for: .milliseconds(30))
                if case .join? = gemeinsam.sheet { joinOn = true }
            }
        }
    }

    // MARK: Join

    private var joinOpen: Binding<Bool> {
        Binding(get: { joinOn },
                set: { if !$0 { joinOn = false; gemeinsam.sheet = nil } })
    }

    @ViewBuilder private var join: some View {
        if let g = joinGroup {
            SwiftlySheetTitle(text: Text(verbatim: g.name))
            VStack(alignment: .leading, spacing: 0) {
                Text(verbatim: g.who)
                    .font(Theme.body)
                    .foregroundStyle(Theme.fontQuiet)
                    .padding(.top, -SwiftlyPending.sheetTitleLift)
                if let condition = g.stateText {
                    Text(verbatim: condition)
                        .font(Theme.small)
                        .foregroundStyle(Theme.accent)
                        .padding(.top, SwiftlyTokens.Spacing.xs)
                }
                Text("Pause und Springen gelten für alle.")
                    .font(Theme.small)
                    .foregroundStyle(Theme.fontVeryQuiet)
                    .padding(.top, SwiftlyTokens.Spacing.railTitle)
                    .padding(.bottom, SwiftlyTokens.Spacing.rowPadH)
                Button {
                    Task { await gemeinsam.join(g) }
                } label: {
                    Text("Beitreten")
                }
                .buttonStyle(.primary(lockedArea: Theme.raised))
                .disabled(gemeinsam.works)
            }
            .padding(.horizontal, Theme.edgeSpacing)
            .padding(.bottom, SwiftlyTokens.Spacing.md)
        }
        SwiftlySheetLine()
        SwiftlySheetCancel { gemeinsam.sheet = nil }
    }

    // MARK: Selection

    private var selectionOpen: Bool { gemeinsam.sheet == .pick }

    @ViewBuilder private var pick: some View {
        SwiftlySheetTitle(text: Text("Läuft gerade"))
        ForEach(takeover) { s in
            SwiftlySheetLine()
            row(symbol: s.devicesCharacter,
                  title: s.deviceName ?? String(localized: "Gerät"),
                  under: s.titleLine,
                  action: Text("Hier weiterschauen")) {
                gemeinsam.sheet = nil
                continueWatching(s)
            }
        }
        ForEach(gemeinsam.group == nil ? gemeinsam.offerings : []) { g in
            SwiftlySheetLine()
            row(symbol: "person.2.fill", title: g.name, under: g.who,
                  action: Text("Beitreten")) {
                Task { await gemeinsam.join(g) }
            }
        }
        SwiftlySheetLine()
        SwiftlySheetCancel { gemeinsam.sheet = nil }
    }

    private func row(symbol: String, title: String, under: String, action: Text,
                       perform: @escaping () -> Void) -> some View {
        Button(action: perform) {
            HStack(spacing: SwiftlyTokens.Spacing.rowPadV) {
                Image(icon: symbol, size: SwiftlyPending.sheetRowGlyph)
                    .font(.swiftlyFixed(SwiftlyTokens.TypeScale.labelFieldMedium))
                    .foregroundStyle(Theme.accent)
                    .frame(width: SwiftlyPending.sheetRowGlyphColumn)
                VStack(alignment: .leading, spacing: 0) {
                    Text(verbatim: title)
                        .font(Theme.listTitle)
                        .foregroundStyle(Theme.font)
                    Text(verbatim: under)
                        .font(Theme.small)
                        .foregroundStyle(Theme.fontQuiet)
                        .lineLimit(1)
                }
                Spacer(minLength: 0)
                action
                    .font(Theme.listTitle)
                    .foregroundStyle(Theme.accent)
            }
            .padding(.horizontal, Theme.edgeSpacing)
            .frame(minHeight: SwiftlyPending.sheetRowHeight)
            .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressRow())
    }
}

/// **The "Gemeinsam schauen" sheet** (name the group, open it). One view, hosted twice: by ``SharedFlows`` above the
/// pages and by the player's sheet host, because on iPhone the player is a UIKit frame over the pages and a sheet drawn by
/// the pages would sit under it. `stage` says which host this is; it opens only for a `createFor` set for its stage
/// (`SharedModel.openCreate(for:on:)`), and the player's host clears the request when the player goes away.
// lint-components: allow flow host: hangs the package sheet of the watch-together flow
struct SharedCreateSheet: View {
    let stage: SharedModel.SheetStage

    @State private var gemeinsam = SharedModel.shared
    @State private var name = ""
    @FocusState private var taps: Bool
    /// The content stays in the tree even closed, and is set one beat before the sheet opens (see ``SharedFlows``).
    @State private var createTitle: Item?
    @State private var createOn = false

    var body: some View {
        Color.clear
            .allowsHitTesting(false)
            .swiftlySheet(opened: createOpen) { create }
            .onChange(of: gemeinsam.createFor?.id) { _, new in
                guard new != nil, gemeinsam.createStage == stage, let title = gemeinsam.createFor else {
                    createOn = false
                    return
                }
                createTitle = title
                name = String(localized: "Filmabend")
                Task { @MainActor in
                    try? await Task.sleep(for: .milliseconds(30))
                    createOn = gemeinsam.createFor != nil && gemeinsam.createStage == stage
                }
            }
            .onDisappear {
                // The player closed with its sheet still requested: nothing may inherit the request.
                if stage == .player, gemeinsam.createStage == .player { gemeinsam.createFor = nil }
            }
    }

    private var createOpen: Binding<Bool> {
        Binding(get: { createOn },
                set: { if !$0 { createOn = false; gemeinsam.createFor = nil; taps = false } })
    }

    @ViewBuilder private var create: some View {
        SwiftlySheetTitle(text: Text("Gemeinsam schauen"))
        if let title = createTitle {
            VStack(alignment: .leading, spacing: 0) {
                Text(verbatim: SharedModel.titleLine(title))
                    .font(Theme.body)
                    .foregroundStyle(Theme.fontQuiet)
                    .padding(.top, -SwiftlyPending.sheetTitleLift)
                    .padding(.bottom, SwiftlyTokens.Spacing.lg)
                Text("Name der Gruppe")
                    .font(Theme.small)
                    .foregroundStyle(Theme.fontVeryQuiet)
                    .padding(.bottom, SwiftlyTokens.Spacing.xs)
                TextField(text: $name) { Text("Filmabend") }
                    .font(.swiftlyFixed(SwiftlyTokens.TypeScale.labelField))
                    .foregroundStyle(Theme.font)
                    .focused($taps)
                    .submitLabel(.done)
                    .padding(.horizontal, SwiftlyTokens.Spacing.rowPadV)
                    .frame(minHeight: SwiftlyTokens.Size.controlHeight)
                    .background(Theme.raised, in: RoundedRectangle(cornerRadius: Theme.cornerField, style: .continuous))
                Text("Alle auf deinem Server sehen die Gruppe und können mit einsteigen. Pause und Springen gelten dann für alle.")
                    .font(Theme.body)
                    .foregroundStyle(Theme.fontQuiet)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.top, SwiftlyTokens.Spacing.rowPadV)
                    .padding(.bottom, SwiftlyTokens.Spacing.rowPadH)
                Button {
                    taps = false
                    Task { await gemeinsam.create(name: name, title: title) }
                } label: {
                    Text("Gruppe öffnen")
                }
                .buttonStyle(.primary(lockedArea: Theme.raised))
                .disabled(gemeinsam.works)
            }
            .padding(.horizontal, Theme.edgeSpacing)
            .padding(.bottom, SwiftlyTokens.Spacing.md)
        }
        SwiftlySheetLine()
        SwiftlySheetCancel { gemeinsam.createFor = nil; taps = false }
    }

}

/// "Left movie night - Rejoin": undo instead of a confirmation.
struct ReturnPathStrip: View {
    let name: String
    let join: () -> Void

    var body: some View {
        VStack {
            Spacer(minLength: 0)
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                Text("\(name) verlassen")
                    .font(.swiftlyFixed(SwiftlyTokens.TypeScale.captionDefault))
                    .foregroundStyle(Theme.font)
                    .lineLimit(1)
                Button(action: join) {
                    Text("Wieder beitreten")
                        .font(.swiftlyFixed(SwiftlyTokens.TypeScale.labelGroup))
                        .foregroundStyle(Theme.accent)
                        .frame(minHeight: SwiftlyTokens.Size.controlHeight)
                        .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressButton())
            }
            .padding(.leading, SwiftlyTokens.Spacing.rowPadH)
            .padding(.trailing, SwiftlyTokens.Spacing.md)
            .background(Theme.area, in: Capsule())
            // **Same spot as any notice** (`Hinweisstreifen`):
            // 34 above the bottom edge, 24 from the side. It used 96 - the
            // strip hung in the lower third.
            .padding(.bottom, (SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.sm))
            .padding(.horizontal, SwiftlyTokens.Spacing.xl)
        }
    }
}
