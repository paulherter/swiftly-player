import JellyfinKit
import SwiftUI
import SwiftlyDesign

/// Where focus can stand on the search page. The keyboard remembers its last key by this, and the
/// results remember their last tile.
enum SearchTarget: Hashable {
    case key(String)
    case hit(String)
    /// A tile of a discover rail. With its rail: one title can stand in two of them.
    case rail(String, String)
    case recent(String)
    case retry
}

/// The measures of the search page, computed from the spec and never typed.
enum SearchLayout {
    /// The design's card: 460 wide with 16 inside on every side.
    static let keyboardWidth: CGFloat = 460
    static let keyboardInset: CGFloat = 16
    /// What is left for the keys: 428. Six 64 keys sit "space-between" in it (gap 8.8).
    static var keysWidth: CGFloat { keyboardWidth - 2 * keyboardInset }
    /// The field and the bottom row are 72 high.
    static let fieldHeight: CGFloat = 72
    /// Left edge of the right column ("Zuletzt gesucht") and its width.
    static let historyLeft: CGFloat = 620
    static let historyWidth: CGFloat = 760
    /// Measured on the simulator (design 620 / cap top 236): the right column landed 21 too far right
    /// and the history 27 too low, so both are taken back here.
    static let columnTrim: CGFloat = 21
    static let historyTrim: CGFloat = 27

    /// 5 posters, 4 gaps: 1240.
    static var resultsWidth: CGFloat {
        CGFloat(TVSpec.searchColumns) * Theme.posterWidth
            + CGFloat(TVSpec.searchColumns - 1) * Theme.gridColumn
    }
}

/// **The on-screen keyboard of the search: a card with the field on top and the keys below.**
///
/// Not `.searchable` and not the system keyboard: that one is a full screen on top of the results, and
/// Android TV has no counterpart, so the two TVs would type differently. Here both draw the same grid
/// (`SearchKeys` in the package) next to the hits, and every letter is on the page at once.
///
/// At rest the keys are bare characters on the card, no surface of their own: forty-odd surfaces next
/// to each other would be a checkerboard, the one surface is the card. In focus a key turns white
/// with dark text, the rule of every button on the TV.
///
/// The field is never focusable. It only shows what was typed, cut at the front when it gets long so
/// that the last letter always stays visible.
struct TVSearchKeyboard: View {
    @Binding var term: String
    var focus: FocusState<SearchTarget?>.Binding
    /// The grey text of the empty field; Live TV says "Sender oder Sendung".
    var placeholder: String = String(localized: "Filme, Serien und Folgen")

    var body: some View {
        VStack(spacing: TVSpec.searchFieldGap) {
            field
            VStack(spacing: TVSpec.searchKeyGap) {
                keys
                bottomRow
            }
        }
        .padding(SearchLayout.keyboardInset)
        .frame(width: SearchLayout.keyboardWidth)
        // **Glass on the left**:
        // the keyboard card is the glass of the bar above it, the field a capsule on it. The card's corner (52) runs
        // concentric with the capsule: its radius plus the inset.
        .swiftlyGlass(.knopf, in: RoundedRectangle(cornerRadius: SwiftlyTVLook.keyboard, style: .continuous))
        // A hardware keyboard on the TV (or a Bluetooth one) types into the field as well.
        .onKeyPress(phases: [.down, .repeat]) { press in
            if press.key == .delete {
                term = SearchKeys.withoutLast(term)
                return .handled
            }
            guard !press.characters.isEmpty else { return .ignored }
            let next = SearchKeys.hardware(press.characters, into: term)
            guard next != term else { return .ignored }
            term = next
            return .handled
        }
    }

    // MARK: Field

    private var caret: some View {
        Rectangle()
            .fill(Theme.accent)
            .frame(width: 3, height: 34)  // tv-spec: unrelated
            .accessibilityHidden(true)
    }

    /// Typed text first, then the caret. It stands still: a blinking one would be a pulse, and the
    /// page has none.
    private var field: some View {
        HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
            Image(icon: "magnifyingglass")
                .font(.app(size: 28, weight: .medium))  // tv-spec: unrelated  // lint-components: allow tv type role pending (Design)
                .foregroundStyle(SwiftlyTokens.Colors.textOnGlass.color)
                .accessibilityHidden(true)
            HStack(spacing: 0) {
                if term.isEmpty {
                    caret
                    Text(placeholder)
                        .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
                        .lineLimit(1)
                        // "Filme, Serien und Folgen" is a little wider than the field at full size.
                        .minimumScaleFactor(0.75)
                        // Design: the caret overlaps the gap by 12, the text follows 4 after it.
                        .padding(.leading, SwiftlyTokens.TV.Spacing.xs)
                } else {
                    // A trailing space is not measured by `Text`; a no-break space is, so the caret
                    // moves when the space key is pressed.
                    Text(verbatim: term.replacingOccurrences(of: " ", with: "\u{00A0}"))
                        .foregroundStyle(SwiftlyTokens.Colors.textOnGlass.color)
                        .lineLimit(1)
                        .truncationMode(.head)
                    caret
                }
            }
            .font(.app(size: 28))  // tv-spec: unrelated  // lint-components: allow tv type role pending (Design)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, SwiftlyTokens.TV.Spacing.md)
        .frame(height: SearchLayout.fieldHeight)
        // It lies on the keyboard's glass: no second glass (that darkened it into a foreign body), only the shared
        // selection surface with the glass rim.
        .swiftlyOnGlass(in: Capsule())
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(placeholder))
        .accessibilityValue(Text(verbatim: term))
    }

    // MARK: Keys

    /// The letter rows: six 64 keys, spread over the card's width.
    private var keys: some View {
        VStack(spacing: TVSpec.searchKeyGap) {
            ForEach(Array(SearchKeys.rows(speech: true, language: AppCore.language).dropLast().enumerated()), id: \.offset) { _, row in
                // The gap of a full row; a shorter row keeps it and starts at the left.
                HStack(spacing: (SearchLayout.keysWidth - CGFloat(SearchKeys.columns) * TVSpec.searchKey) / CGFloat(SearchKeys.columns - 1)) {
                    ForEach(row, id: \.id) { key in keyButton(key) }
                }
                .frame(width: SearchLayout.keysWidth, alignment: .leading)
            }
        }
    }

    /// Delete and microphone: two 36 symbols, 72 high, "space-around" in the card.
    private var bottomRow: some View {
        HStack(spacing: SearchLayout.keysWidth - 2 * width(3)) {
            ForEach(SearchKeys.rows(speech: true, language: AppCore.language).last ?? [], id: \.id) { key in
                keyButton(key)
            }
        }
        .frame(width: SearchLayout.keysWidth)
    }

    private func width(_ span: Int) -> CGFloat {
        CGFloat(span) * TVSpec.searchKey + CGFloat(span - 1) * TVSpec.searchKeyGap
    }

    @ViewBuilder
    private func keyButton(_ key: SearchKeys.Key) -> some View {
        switch key.kind {
        case .letter:
            Button {
                term = SearchKeys.typed(key.character, into: term)
            } label: {
                Text(verbatim: key.character).font(.app(size: 30, weight: .semibold))  // lint-components: allow tv type role pending (Design)
            }
            .buttonStyle(SearchKeyStyle())
            .frame(width: width(key.span), height: TVSpec.searchKey)
            .focused(focus, equals: .key(key.id))

        case .space:
            Button {
                term = SearchKeys.withSpace(term)
            } label: {
                Image(icon: "space").font(.app(size: 30, weight: .semibold))  // lint-components: allow tv type role pending (Design)
            }
            // At the start of a word and after a space the key does nothing. It stays focusable so
            // that the focus paths do not jump.
            .buttonStyle(SearchKeyStyle(muted: !SearchKeys.spaceFits(term)))
            .frame(width: width(key.span), height: TVSpec.searchKey)
            .focused(focus, equals: .key(key.id))
            .accessibilityLabel(Text("Leerzeichen"))

        case .delete:
            Button {
                // A click that comes with the release of a hold finds the field empty and does nothing, so it needs no mark
                // (a mark stayed set when no click came, and ate the next press).
                term = SearchKeys.withoutLast(term)
            } label: {
                Image(icon: "delete.left").font(.app(size: 36, weight: .medium))  // tv-spec: unrelated  // lint-components: allow tv type role pending (Design)
            }
            .buttonStyle(SearchKeyStyle(muted: false))
            .frame(width: width(key.span), height: SearchLayout.fieldHeight)
            .focused(focus, equals: .key(key.id))
            // Hold for half a second: everything goes. No fourth key "clear all".
            .onLongPressGesture(minimumDuration: 0.5) {
                guard !term.isEmpty else { return }
                term = ""
            }
            .accessibilityLabel(Text("Löschen"))
            .accessibilityHint(Text("Halten löscht alles"))

        case .speak:
            SpeakKey(term: $term, focus: focus, id: key.id, placeholder: placeholder)
                .frame(width: width(key.span), height: SearchLayout.fieldHeight)
        }
    }
}

/// **The mic key is a real text field.** Only a field that the remote has focused and clicked opens the
/// system keyboard, and only that keyboard lets the Siri button dictate. A button that tried to open a
/// hidden field did nothing on the TV. So the field *is* the key: it looks like the other keys, a click
/// opens the system input, the Siri button dictates into it, and what is said lands in the search term.
private struct SpeakKey: View {
    @Binding var term: String
    var focus: FocusState<SearchTarget?>.Binding
    let id: String
    /// The field's grey text, also over the system keyboard.
    let placeholder: String

    private var focused: Bool { focus.wrappedValue == .key(id) }

    var body: some View {
        TextField(placeholder, text: $term)  // lint-components: allow tv system keyboard field, package search field has no tv mode
            .textFieldStyle(.plain)
            .autocorrectionDisabled()
            .foregroundStyle(.clear)
            .tint(.clear)
            .focused(focus, equals: .key(id))
            .opacity(TVSpec.hiddenFieldOpacity)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .overlay {
                Image(icon: "mic")
                    .font(.app(size: 36, weight: .medium))  // tv-spec: unrelated  // lint-components: allow tv type role pending (Design)
                    .foregroundStyle(focused ? Theme.reason : SwiftlyTokens.Colors.textOnGlass.color)
                    .allowsHitTesting(false)
            }
            .background(focused ? Theme.focusWhite : .clear,
                        in: RoundedRectangle(cornerRadius: SwiftlyTVLook.key, style: .continuous))
            .scaleEffect(focused ? Theme.focusPillMagnifier : 1)
            .animation(Theme.focusAnimation, value: focused)
            .accessibilityLabel(Text("Sprechen"))
    }
}

/// A key: bare character at rest, white surface with dark character in focus, no growth.
private struct SearchKeyStyle: ButtonStyle {  // lint-components: allow tv focus style, package tv mode pending
    /// The key does nothing right now (space after a space, delete on an empty field).
    var muted = false

    func makeBody(configuration: Configuration) -> some View {
        ContentBody(configuration: configuration, muted: muted)
    }

    private struct ContentBody: View {
        let configuration: ButtonStyleConfiguration
        let muted: Bool
        @Environment(\.isFocused) private var focus

        var body: some View {
            configuration.label
                .foregroundStyle(character)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(surface, in: RoundedRectangle(cornerRadius: SwiftlyTVLook.key, style: .continuous))
                .scaleEffect((focus ? Theme.focusPillMagnifier : 1) * (configuration.isPressed ? TVSpec.pressScale : 1))
                .animation(Theme.focusAnimation, value: focus)
                .animation(Theme.pressCurve(configuration.isPressed), value: configuration.isPressed)
        }

        /// A muted key in focus gets only the calm surface, not white, and keeps a readable character.
        private var surface: Color {
            guard focus else { return .clear }
            return muted ? Theme.focusArea : Theme.focusWhite
        }

        private var character: Color {
            if focus { return muted ? Theme.fontQuiet : Theme.reason }
            return muted ? Theme.fontVeryQuiet : SwiftlyTokens.Colors.textOnGlass.color
        }
    }
}
