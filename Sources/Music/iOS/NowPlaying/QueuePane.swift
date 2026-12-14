import SwiftUI
import SwiftlyMusicCore

private typealias Tok = SwiftlyDesignTokens.Touch
private typealias Pal = SwiftlyDesignTokens.Palette

/// **A row that is lifted by its handle** (`from` and `to` are indices among the upcoming rows, `y` the finger's way).
/// `settled`: the row has glided into its slot and waits for the core's new order.
struct QueueDrag: Equatable {
    var id: UInt64
    var from: Int
    var to: Int
    var y: CGFloat
    var settled = false
}

/// The lifted row's travel from its slot. **A reference read only by the lifted row** (`QueueLiftOffset`): a finger
/// event moves that one row and does not run the pane's body, nor any other row's.
@Observable
final class QueueLift {
    var y: CGFloat = 0
}

/// What the drag and the edge scroll share (not observed: gestures and the display link read and write it).
final class QueueScroll {
    weak var view: UIScrollView?
    /// The list's offset when the lift began, and the finger's travel and place (window space) since then.
    var startOffset: CGFloat = 0
    var translation: CGFloat = 0
    var finger: CGFloat = 0
    var count = 0
    var link: EdgeLink?
}

/// A display link that calls `step` with the length of a frame while the lifted row sits near the list's edge.
final class EdgeLink: NSObject {
    private var link: CADisplayLink?
    private let step: (CFTimeInterval) -> Void

    init(_ step: @escaping (CFTimeInterval) -> Void) {
        self.step = step
        super.init()
        let link = CADisplayLink(target: self, selector: #selector(fire(_:)))
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    func stop() { link?.invalidate(); link = nil }
    @objc private func fire(_ link: CADisplayLink) { step(link.targetTimestamp - link.timestamp) }
}

/// Finds the `UIScrollView` the list lives in, so the edge scroll can move it by points without any SwiftUI state.
private struct ScrollFinder: UIViewRepresentable {
    let found: (UIScrollView) -> Void

    func makeUIView(context: Context) -> UIView {
        let view = Finder()
        view.found = found
        return view
    }
    func updateUIView(_ view: UIView, context: Context) {}

    private final class Finder: UIView {
        var found: ((UIScrollView) -> Void)?
        override func didMoveToWindow() {
            super.didMoveToWindow()
            if let scroll = sequence(first: superview, next: { $0?.superview }).compactMap({ $0 as? UIScrollView }).first { found?(scroll) }
        }
    }
}

/// The lifted row follows the finger; every other row stands in its slot and reads nothing.
private struct QueueLiftOffset: ViewModifier {
    let lift: QueueLift
    let active: Bool

    func body(content: Content) -> some View {
        let y = active ? lift.y : 0
        content
            .offset(y: y)
            #if DEBUG
            .background(BlattValueProbe(name: active ? "lift.y" : "-", v: y))
            #endif
    }
}

/// **The queue in the Wiedergabe head** (Apple Music's behaviour, the Player's look): what comes after the running song
/// (that one is the head row).
///
/// - Tap plays that row. A handle on the right lifts a row (it follows the finger 1:1, the others make room under
///   a spring, a tick for every slot); on release it glides into its slot and the move goes to the core.
/// - A swipe to the left shows "Entfernen"; a long swipe or a tap on it removes the row, and a notice with
///   "Rückgängig" stays for five seconds (`queue.undoTitle`).
/// - Shuffle and repeat at the top, "Alle entfernen" next to "Als Nächstes".
/// Played rows are not shown (the queue starts at the running song).
struct QueuePane: View {
    let now: NowPlayingSource
    let active: Bool

    @State private var drag: QueueDrag?
    @State private var lift = QueueLift()
    @State private var scroll = QueueScroll()

    private static let rowHeight = LibraryMetric.songHeight
    private static let settle = Animation.spring(duration: 0.25, bounce: 0)   // token-lint: allow rows making room, no token yet

    private struct AnimKey: Equatable { let count: Int; let dragged: UInt64? }

    private var rows: [QueueRow] { now.queue.rows }
    private var upcoming: [QueueRow] { rows.filter { $0.place == .upcoming } }
    /// Index of the first upcoming row among all rows (what the core's move counts in).
    private var base: Int { rows.firstIndex { $0.place == .upcoming } ?? rows.count }

    var body: some View {
        #if DEBUG
        let _ = BlattHook.count?("queue.body")
        #endif
        let up = upcoming
        ZStack(alignment: .bottom) {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    // The running song is the head row above the pane (`HeadRow`); the pane starts with what comes,
                    // so no song shows twice (Paul, element 9). No heading over the head row (Paul 05.12.): the first
                    // text stands where the lyrics' first line stands, so lyrics and queue swap without a jump.
                    HStack(alignment: .firstTextBaseline) {
                        sectionTitle(Text("Als Nächstes"))
                        Spacer(minLength: 0)
                        if !up.isEmpty {
                            Button { now.onClearUpcoming() } label: {
                                Text("Alle entfernen")
                                    .growing(Theme.listTitleStep)
                                    .foregroundStyle(Theme.fontQuiet)
                                    // 44 pt target without making the header taller: it would push the title down.
                                    .contentShape(Rectangle().inset(by: -12))   // token-lint: allow 44 pt target around the text
                            }
                            .buttonStyle(Theme.PressButton())
                        }
                    }
                    toggles
                    ForEach(Array(up.enumerated()), id: \.element.entry) { i, row in
                        QueueRowView(row: row, playing: false, kind: .upcoming, now: now,
                                     handle: handle(for: row, at: i, count: up.count), shift: shift(of: i, entry: row.entry),
                                     lifted: drag?.id == row.entry,
                                     moveUp: i > 0 ? { now.onMoveInQueue(base + i, base + i - 1) } : nil,
                                     moveDown: i < up.count - 1 ? { now.onMoveInQueue(base + i, base + i + 1) } : nil)
                            .modifier(QueueLiftOffset(lift: lift, active: drag?.id == row.entry))
                            .zIndex(drag?.id == row.entry ? 1 : 0)
                            .transition(.opacity)
                    }
                    if up.isEmpty {
                        Text("Danach kommt nichts mehr.")
                            .growing(Theme.bodyStep)
                            .foregroundStyle(Theme.fontVeryQuiet)
                            .padding(.horizontal, Theme.edgeSpacing)
                            .padding(.top, 12)   // token-lint: allow empty line under its header
                    }
                }
                .padding(.horizontal, CGFloat(Tok.musicSheetInset) - Theme.edgeSpacing)
                .padding(.bottom, 72)   // token-lint: allow the last row clears the undo notice
                .animation(Theme.motionReduced || drag != nil ? nil : Self.settle, value: AnimKey(count: up.count, dragged: drag?.id))
                .background(ScrollFinder { scroll.view = $0 })
            }
            .scrollIndicators(.hidden)
            .scrollDisabled(drag != nil)

            undo
        }
        // The notice's transition only plays inside an animation (as the other notices do).
        .animation(Motion.noticeEase, value: now.queue.undoTitle)
        // A drag cancelled by the system (or whose row went away) never reaches onEnded: drop the lift when the pane goes.
        .onDisappear {
            scroll.link?.stop()
            scroll.link = nil
            endDrag()
        }
        #if DEBUG
        .onChange(of: now.debugDrag) { _, new in drag = new; lift.y = new?.y ?? 0 }
        #endif
        .onChange(of: rows) { _, _ in
            // The core's new order arrived: the row stands in its slot, the lift is over (no motion).
            if drag?.settled == true { endDrag() }
        }
    }

    // MARK: Parts

    private func sectionTitle(_ text: Text) -> some View {
        text
            .growing(Theme.categoryLargeStep)
            .foregroundStyle(Theme.font)
            .padding(.horizontal, Theme.edgeSpacing)
            .padding(.top, 8)       // token-lint: allow same top as the lyrics' first line (LyricsPane)
            .padding(.bottom, 4)    // token-lint: allow section gap in the queue
            .accessibilityAddTraits(.isHeader)
    }

    /// Shuffle and repeat as two pills, accent when on (the same intents as the transport row).
    private var toggles: some View {
        HStack(spacing: 8) {   // token-lint: allow pill gap
            pill(icon: "shuffle", title: Text("Zufall"), on: now.shuffle,
                 value: now.shuffle ? Text("An") : Text("Aus")) { now.toggleShuffle() }
            pill(icon: now.repeatMode == .one ? "repeat.1" : "repeat", title: Text("Wiederholen"),
                 on: now.repeatMode != .off,
                 value: now.repeatMode == .one ? Text("Eins") : now.repeatMode == .off ? Text("Aus") : Text("Alle")) { now.cycleRepeat() }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, Theme.edgeSpacing)
        .padding(.top, 4)      // token-lint: allow pills under their header
        .padding(.bottom, 8)   // token-lint: allow pills above the first row
    }

    private func pill(icon: String, title: Text, on: Bool, value: Text, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 6) {   // token-lint: allow icon to word
                Image(icon: icon, size: 15)
                    .font(.app(size: 15))
                title.growing(Theme.listTitleStep)
            }
            .foregroundStyle(on ? Theme.accent : Theme.font)
            .padding(.horizontal, 14)   // token-lint: allow pill inset, no token yet
            .frame(minHeight: 36)       // token-lint: allow pill height, no token yet
            .background(Theme.raised, in: Capsule())
            .padding(.vertical, 4)      // token-lint: allow hit target grows 36 to 44
            .contentShape(Rectangle())
            .padding(.vertical, -4)     // token-lint: allow layout stays at 36
        }
        .buttonStyle(Theme.PressButton())
        .accessibilityValue(value)
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    /// The notice after a removal: the title, "Rückgängig", five seconds, then it is over.
    @ViewBuilder private var undo: some View {
        if let title = now.queue.undoTitle {
            HStack(spacing: 12) {   // token-lint: allow notice gap
                Text(title.isEmpty ? String(localized: "Aus der Warteschlange entfernt") : String(localized: "„\(title)“ entfernt"))
                    .growing(Theme.bodyStep)
                    .foregroundStyle(Theme.font)
                    .lineLimit(1)
                    .truncationMode(.middle)   // a long title gives way, "entfernt" stays readable
                    .frame(maxWidth: .infinity, alignment: .leading)
                Button { now.onRestoreRemoved() } label: {
                    Text("Rückgängig")
                        .growing(Theme.listTitleStep)
                        .foregroundStyle(Theme.accent)
                        .frame(minHeight: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressButton())
            }
            .padding(.horizontal, 16)   // token-lint: allow notice inset, as the connect notice
            .background(Theme.raised, in: Capsule())
            .overlay { Capsule().strokeBorder(Theme.margin, lineWidth: 1) }
            .padding(.horizontal, Theme.edgeSpacing)
            .padding(.bottom, 12)   // token-lint: allow notice clear of the soft bottom edge
            .transition(Motion.notice)
            .task(id: "\(title)#\(now.queue.rows.count)") {
                try? await Task.sleep(for: .seconds(5))
                if !Task.isCancelled { now.onDismissUndo() }
            }
        }
    }

    // MARK: Reorder

    /// How far a row stands from its slot while another is lifted: the ones the lifted row passes make room.
    private func shift(of i: Int, entry: UInt64) -> CGFloat {
        guard let drag, drag.id != entry else { return 0 }
        if drag.from < drag.to, i > drag.from, i <= drag.to { return -Self.rowHeight }
        if drag.from > drag.to, i >= drag.to, i < drag.from { return Self.rowHeight }
        return 0
    }

    private func handle(for row: QueueRow, at i: Int, count: Int) -> AnyGesture<DragGesture.Value> {
        AnyGesture(DragGesture(minimumDistance: 0, coordinateSpace: .global)
            .onChanged { value in
                if drag == nil {
                    UIImpactFeedbackGenerator(style: .light).impactOccurred()
                    SheetProbe.mark("queue lift row=\(i)")
                    beginLift(id: row.entry, from: i, count: count)
                }
                scroll.translation = value.translation.height
                scroll.finger = value.location.y
                follow()
            }
            .onEnded { value in
                scroll.link?.stop()
                scroll.link = nil
                guard let d = drag, d.id == row.entry else { return }
                let final = CGFloat(d.to - d.from) * Self.rowHeight
                // The row glides into its slot at the speed the finger let go with.
                let remaining = final - lift.y
                // A tap on the handle moves nothing: no animation would run, so finish right away.
                guard remaining != 0 else { finish(d); return }
                let seed = remaining == 0 ? 0 : Double(max(-25, min(25, value.velocity.height / remaining)))
                withAnimation(Theme.motionReduced ? nil : .interpolatingSpring(Spring(duration: 0.25, bounce: 0), initialVelocity: seed)) {   // token-lint: allow rows making room, no token yet
                    lift.y = final
                } completion: { finish(d) }
            })
    }

    private func beginLift(id: UInt64, from: Int, count: Int) {
        scroll.link?.stop()   // a lift whose end never arrived must not leave its link running
        scroll.startOffset = scroll.view?.contentOffset.y ?? 0
        scroll.count = count
        lift.y = 0
        drag = QueueDrag(id: id, from: from, to: from, y: 0)
        scroll.link = EdgeLink { dt in edgeScroll(dt) }
    }

    /// The lifted row sits where the finger is: its travel is the finger's plus what the list has scrolled since.
    private func follow() {
        guard let d = drag else { return }
        let scrolled = (scroll.view?.contentOffset.y ?? 0) - scroll.startOffset
        let y = scroll.translation + scrolled
        lift.y = y
        let to = min(max(Int((CGFloat(d.from) + y / Self.rowHeight).rounded()), 0), max(scroll.count - 1, 0))
        if to != d.to {
            UISelectionFeedbackGenerator().selectionChanged()
            withAnimation(Theme.motionReduced ? nil : Self.settle) { drag?.to = to }
        }
    }

    /// While the lifted row is within 40 pt of the list's top or bottom edge the list scrolls under it, faster the
    /// closer the finger gets to the edge (600 pt/s at the edge), so a long queue can be reordered across the screen.
    private func edgeScroll(_ dt: CFTimeInterval) {
        guard drag != nil, let view = scroll.view else { return }
        let frame = view.convert(view.bounds, to: nil)
        let zone: CGFloat = 40   // token-lint: allow edge zone of the reorder scroll, no token yet
        let speed: CGFloat = 600   // token-lint: allow reorder scroll speed, no token yet
        let toTop = max(0, min(1, 1 - (scroll.finger - frame.minY) / zone))
        let toBottom = max(0, min(1, 1 - (frame.maxY - scroll.finger) / zone))
        let direction = toBottom - toTop
        guard direction != 0 else { return }
        let low = -view.adjustedContentInset.top
        let high = max(view.contentSize.height + view.adjustedContentInset.bottom - view.bounds.height, low)
        let next = min(max(view.contentOffset.y + direction * speed * CGFloat(dt), low), high)
        guard next != view.contentOffset.y else { return }
        #if DEBUG
        BlattHook.count?("edge.step")
        #endif
        view.contentOffset.y = next
        follow()
    }

    /// The row stands in its slot: tell the core, keep the picture until its new order arrives.
    private func finish(_ d: QueueDrag) {
        guard d.from != d.to else { endDrag(); return }
        SheetProbe.mark("queue move from=\(d.from) to=\(d.to) id=\(d.id)")
        drag?.settled = true
        now.onMoveInQueue(base + d.from, base + d.to)
        Task {
            try? await Task.sleep(for: .milliseconds(600))   // the core answered long ago; never stay lifted
            if drag?.settled == true { endDrag() }
        }
    }

    private func endDrag() {
        var plain = Transaction(animation: nil)
        plain.disablesAnimations = true
        withTransaction(plain) { drag = nil; lift.y = 0 }
    }
}

private extension Array {
    subscript(safe i: Int) -> Element? { indices.contains(i) ? self[i] : nil }
}

/// One row of the queue: cover, title, artist, and for the coming ones the handle; swipe left removes (the same swipe
/// as in the song lists, `SongSwipeRow`: the row follows the finger 1:1 with a rubber band, lets go at the finger's speed
/// and leaves with it when it is removed).
private struct QueueRowView: View {
    enum Kind { case current, upcoming }

    let row: QueueRow
    let playing: Bool
    let kind: Kind
    let now: NowPlayingSource
    let handle: AnyGesture<DragGesture.Value>?
    let shift: CGFloat
    let lifted: Bool
    /// The same core move as the drag, one slot up or down, for VoiceOver and Switch Control.
    var moveUp: (() -> Void)?
    var moveDown: (() -> Void)?

    var body: some View {
        #if DEBUG
        let _ = BlattHook.count?("queue.row")
        #endif
        SongSwipeRow(leading: nil, trailing: removal, onTap: { if kind == .upcoming { now.onPlayFromQueue(row.entry) } }) {
            content
        }
        .frame(height: LibraryMetric.songHeight)
        .dynamicTypeSize(...playerTextCap)   // the drag math needs the fixed row height
        .background(lifted ? Theme.raised : .clear)
        .opacity(lifted ? 0.96 : 1)
        .scaleEffect(lifted && !Theme.motionReduced ? 1.02 : 1)
        .offset(y: shift)
        .animation(Theme.motionReduced ? nil : .spring(duration: 0.25, bounce: 0), value: shift)   // token-lint: allow rows making room, no token yet
        .animation(Theme.motionReduced ? nil : .spring(duration: 0.25, bounce: 0), value: lifted)  // token-lint: allow lift, no token yet
        .accessibilityElement(children: .combine)
        .accessibilityActions {
            if let moveUp { Button("Nach oben", action: moveUp) }
            if let moveDown { Button("Nach unten", action: moveDown) }
        }
    }

    /// Only the coming rows can be removed; the running one has no swipe.
    private var removal: SwipeAct? {
        guard kind == .upcoming else { return nil }
        return SwipeAct(symbol: "minus.circle", label: "Entfernen", color: Color(token: Pal.stateError), destructive: true, leaves: true) {
            now.onRemoveFromQueue(row.entry)
        }
    }

    private var content: some View {
        HStack(spacing: 12) {   // token-lint: allow draft 8 row gap
            HStack(spacing: 12) {   // token-lint: allow draft 8 row gap
                CoverImage(urls: row.cover, tintKey: nil, side: LibraryMetric.songCover)
                    .clipShape(RoundedRectangle(cornerRadius: Theme.cornerSmall, style: .continuous))
                    .overlay {
                        if kind == .current {
                            ZStack {
                                Color.black.opacity(0.45)   // token-lint: allow playing veil on a cover
                                Image(icon: playing ? "waveform" : "pause.fill", size: 18)
                                    .font(Theme.glyphControlSmall)
                                    .foregroundStyle(Theme.accent)
                            }
                            .clipShape(RoundedRectangle(cornerRadius: Theme.cornerSmall, style: .continuous))
                        }
                    }
                VStack(alignment: .leading, spacing: 2) {   // token-lint: allow draft 8 title to line
                    Text(verbatim: row.title)
                        .growing(Theme.bodyLargeStep)
                        .foregroundStyle(kind == .current ? Theme.accent : Theme.font)
                        .lineLimit(1)
                    if let artist = row.artist {
                        Text(verbatim: artist)
                            .growing(Theme.captionDefaultStep)
                            .foregroundStyle(Theme.fontQuiet)
                            .lineLimit(1)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            if let handle {
                Image(icon: "line.3.horizontal", size: 18)
                    .font(Theme.glyphControlSmall)
                    .foregroundStyle(Theme.fontVeryQuiet)
                    .frame(width: 44, height: LibraryMetric.songHeight)
                    .contentShape(Rectangle())
                    .highPriorityGesture(handle)
                    .accessibilityHidden(true)
            }
        }
        .padding(.horizontal, Theme.edgeSpacing)
        .frame(height: LibraryMetric.songHeight)
    }
}
