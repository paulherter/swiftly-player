import JellyfinKit
import SwiftUI
import SwiftlyDesign

/// **The next episode as a glass card at the bottom right** (v2 `.nx`: the still and two lines on top, the quiet
/// pill "Abspann" and the filled countdown pill under them). Timings and springs live in ``EpisodeCard`` in the
/// package; the card itself is ``SwiftlyPlayerNextCard``; here the placement, the still that zooms into the
/// picture, and the motion for iPhone and iPad.
///
/// Everything hangs on three values the player moves with springs: `present` (slide
/// in/out), `zoom` (card to full image) and `image` (opacity of the thumbnail
/// while the new episode plays underneath). Each spring starts from the current
/// state, so tapping mid-motion causes no jump.
///
/// **Fully inside the safe area:** layout is computed from the edges of the
/// safe area, not the screen, and the card gets narrower on narrow devices
/// (``Folgenkarte/breite(_:safeWidth:gross:)``). Otherwise the title ran off
/// the bottom of the screen.
///
/// **Dismissing is unambiguous:** the round X at the card corner, or swiping
/// away to the right or down. Tapping the image brings up the controls; the card
/// then leaves, the countdown waits, and the card returns with the controls
/// (`OfferingLayer.cardWaitsControls`).
struct EpisodeNextLayer: View {
    let episode: Item
    let imageAddress: URL?
    let pad: Bool
    /// Right margin, like the controls.
    let page: CGFloat
    let present: Bool
    let zoom: Double
    let detailsPresent: Bool
    let image: Double
    let fillContent: FillClock
    let rest: Int
    let onTap: () -> Void
    let cancel: () -> Void

    @State private var drag: CGSize = .zero

    private var metrics: EpisodeCard.Metrics { EpisodeCard.iPhone }

    /// **The window's safe margins.** The reader itself extends beyond the safe
    /// area and then reports zero (measured in the simulator, iPhone 17 Pro Max in
    /// landscape: 0 instead of 62 left and right), so take it from the window, and
    /// the larger of the two.
    private func safe(_ g: GeometryProxy) -> EdgeInsets {
        let f = UIApplication.shared.connectedScenes
            .compactMap { ($0 as? UIWindowScene)?.keyWindow }.first?.safeAreaInsets ?? .zero
        let e = g.safeAreaInsets
        return EdgeInsets(top: max(e.top, f.top), leading: max(e.leading, f.left),
                          bottom: max(e.bottom, f.bottom), trailing: max(e.trailing, f.right))
    }

    /// Where the glass card sits, inside the safe area: on the right margin of the controls, 16 above the bottom edge.
    private func card(_ g: GeometryProxy) -> CGRect {
        let safe = safe(g)
        let safeWidth = g.size.width - safe.leading - safe.trailing
        let width = SwiftlyPlayerNextCard.width(safeWidth: safeWidth, page: page)
        let height = SwiftlyPlayerNextCard.height
        return CGRect(x: g.size.width - safe.trailing - page - width,
                      y: g.size.height - safe.bottom - SwiftlyPending.playerBottom - height,
                      width: width, height: height)
    }

    /// The still inside the card: the part that zooms into the picture.
    private func thumb(_ card: CGRect) -> CGRect {
        CGRect(x: card.minX + SwiftlyPending.playerNextPad, y: card.minY + SwiftlyPending.playerNextPad,
               width: SwiftlyPending.playerNextThumbWidth, height: SwiftlyPending.playerNextThumbHeight)
    }

    var body: some View {
        GeometryReader { g in
            let card = card(g)
            let offset = zoom > 0 ? .zero : drag
            ZStack(alignment: .topLeading) {
                // The gradient only fades; it does not move with the card.
                EpisodesScrim()
                    .swiftlyFollowsFade()
                    .opacity(detailsPresent && present ? 1 : 0)
                    .animation(detailsCurve, value: detailsPresent)
                    .allowsHitTesting(false)

                Group {
                    SwiftlyPlayerNextCard(
                        kicker: Text("Nächste Folge"), title: title,
                        endLabel: Text("Abspann"), playLabel: Text("In \(rest) s"),
                        playHint: Text("Startet in \(rest) Sekunden"),
                        fill: { fillContent.share(now: $0) },
                        onEnd: { AppLog.writeOut("[Karte] Abspann gedrückt"); cancel() }, onPlay: onTap)
                        .appParts()
                        .appMenuLook()
                        .frame(width: card.width, height: card.height)
                        .offset(x: card.minX, y: card.minY)
                        .swiftlyFade(zoom > 0 ? 1 - zoom : (detailsPresent ? 1 : 0))
                        .animation(detailsCurve, value: detailsPresent)
                        .allowsHitTesting(detailsPresent && zoom == 0)

                    Button(action: onTap) {
                        cardImage
                            .modifier(CardsShape(zoom: zoom, card: thumb(card), whole: g.size,
                                                 corner: SwiftlyPending.playerNextThumbRadius))
                    }
                    .buttonStyle(Theme.PressButton())
                    .disabled(zoom > 0)
                    .swiftlyFollowsFade()
                    .modifier(CardsStatus(zoom: zoom, card: thumb(card), whole: g.size))
                    .accessibilityLabel(Text("Nächste Folge abspielen: \(abbreviation)"))
                    .accessibilityValue(Text("Startet in \(rest) Sekunden"))
                    .accessibilityAction(named: Text("Karte schließen"), cancel)
                }
                .offset(offset)
                .gesture(swipe, including: zoom > 0 ? .none : .all)
                // **Only the card moves in and out**, from the right, from 94% size, with
                // opacity.
                .swiftlyFade(present)
                .scaleEffect(zoom > 0 ? 1 : (present ? 1 : EpisodeCard.startMetric),
                             anchor: UnitPoint(x: card.midX / max(g.size.width, 1),
                                               y: card.midY / max(g.size.height, 1)))
                .offset(x: present || Theme.motionReduced ? 0 : EpisodeCard.offset)
            }
            #if DEBUG
            .onChange(of: card, initial: true) { _, k in
                let s = safe(g)
                AppLog.writeOut("[Karte] Rahmen \(Int(k.minX)),\(Int(k.minY)) \(Int(k.width))×\(Int(k.height))"
                    + " · Karte bis \(Int(k.maxY)) · Schirm \(Int(g.size.width))×\(Int(g.size.height))"
                    + " · sicher o\(Int(s.top)) l\(Int(s.leading)) u\(Int(s.bottom)) r\(Int(s.trailing))"
                    + " · unten frei \(Int(g.size.height - s.bottom - k.maxY))"
                    + " · rechts frei \(Int(g.size.width - s.trailing - k.maxX))")
            }
            #endif
        }
        .ignoresSafeArea()
        // Gone is gone: forget the swipe once the card has left.
        .onChange(of: present) { _, now in
            guard !now else { return }
            Task {
                try? await Task.sleep(for: .milliseconds(600))
                var still = Transaction()
                still.disablesAnimations = true
                withTransaction(still) { drag = .zero }
            }
        }
    }

    /// Follows the finger right and down; far enough or with enough momentum the
    /// card is gone, otherwise it springs back.
    private var swipe: some Gesture {
        DragGesture(minimumDistance: 12)
            .onChanged { w in
                let z = EpisodeCard.dragged(Double(w.translation.width), Double(w.translation.height))
                drag = CGSize(width: z.x, height: z.y)
            }
            .onEnded { w in
                let t = w.translation, p = w.predictedEndTranslation
                if EpisodeCard.swipedAway(x: Double(t.width), y: Double(t.height),
                                           momentumX: Double(p.width), momentumY: Double(p.height)) {
                    AppLog.writeOut("[Karte] weggewischt")
                    cancel()
                } else {
                    let f = EpisodeCard.spring(EpisodeCard.distanceOmega)
                    // The spring carries the finger's release speed: the share of the way back per second (0 without a drag).
                    let d2 = Double(drag.width * drag.width + drag.height * drag.height)
                    let v0 = d2 > 0 ? -Double(w.velocity.width * drag.width + w.velocity.height * drag.height) / d2 : 0
                    withAnimation(Theme.motionReduced ? Theme.fadeReduced
                                  // lint-motion: allow the release keeps the finger's velocity (EpisodeCard spec)
                                  : .interpolatingSpring(mass: 1, stiffness: f.stiffness,
                                                         damping: f.damping, initialVelocity: v0)) {
                        drag = .zero
                    }
                }
            }
    }

    /// The ring and lines go into ``Folgenkarte/angabenAus`` at the start.
    private var detailsCurve: Animation {
        SwiftlyMotion.resolve(SwiftlyMotion.toggle, reduceMotion: Theme.motionReduced)
    }

    // From the package (`episodeCode`), no longer by hand: it was hard-coded
    // as "F", also in English, where it is "E".
    private var abbreviation: String {
        episode.episodeCode ?? episode.name
    }

    /// "S2 · F3 · Name" in the card's title line.
    private var title: String {
        [episode.episodeCode, episode.name].compactMap { $0 }.joined(separator: " · ")
    }

    private var cardImage: some View {
        ZStack {
            Color.black
            Picture(url: imageAddress, corner: 0)
                .opacity(image)
        }
    }
}
