import AVFoundation
import CoreMedia
import CoreText
import JellyfinKit
import MediaAccessibility
import SwiftUI
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif

#if canImport(UIKit)
private typealias PlatformFont = UIFont
#else
private typealias PlatformFont = NSFont
#endif

// MARK: - What the player surface lists

/// **One entry of the audio or subtitle list.** The tracks are the server's streams; the panels
/// only need the id and the names.
struct SurfaceTrack {
    let trackId: String
    let trackName: String
    let prettyName: String
    var stream: MediaStream?
    var isSelected = false

    init(stream: MediaStream, name: String, selected: Bool) {
        trackId = "av-\(stream.type ?? "")-\(stream.index ?? -1)"
        trackName = name
        prettyName = name
        self.stream = stream
        isSelected = selected
    }
}

// MARK: - The request a play brings along

/// **Everything the engine needs besides the address**, set with the track request before
/// `play`: what the server (or the download's stored metadata) says about the file.
struct EngineRequest: Sendable {
    let itemID: String
    /// The unchanged file, as the server describes it.
    let source: MediaSource
    /// The text subtitles the app draws itself, one file per track.
    let subtitleFiles: [SubtitleFile]
    /// The server converts the video (plan method transcode): no Dolby Vision reaches the engine.
    var transcoded = false
}

// MARK: - Subtitle text drawn by the app
/// **The app draws the subtitles itself** (text and pictures) over the picture, in the saved
/// look: size relative to the picture height, outline in percent of the font height, shadow
/// straight down, bottom margin 16 plus the raised step.
@MainActor
final class SubtitleOverlay {
    let layer = CALayer()
    /// The line as saved. For a line with Arabic, Hebrew, Indic ... runs these runs are only the
    /// (thinner) outline, and ``fill`` draws the letters on top of it.
    private let text = CATextLayer()
    private let fill = CATextLayer()
    /// **The caption box: one shape for all lines**, black at full strength with the box's opacity on the layer, so
    /// two lines that meet are not darker where they overlap, and every corner is rounded.
    private let boxLayer = CAShapeLayer()
    /// "Wie im System": the caption window, one rounded rectangle behind all lines (the system's window colour and corner radius).
    private let windowLayer = CAShapeLayer()
    private var shown: String?
    private var shownRuns: [ASSRun] = []
    private var shownIn: (CGRect, CGRect)?
    /// The saved look. Taken from the store when the overlay is made and **again whenever the store changes**: the
    /// settings of the other devices arrive from the server a moment after launch, and the look can be changed
    /// while a title plays. An overlay made with an explicit look (tests) keeps it.
    private(set) var saved: SubtitleLook {
        didSet {
            #if DEBUG
            Self.probe?("changed", saved)
            #endif
        }
    }
    #if DEBUG
    /// The live run's window into the overlay: called with "made" and "changed" and the look drawn from then on.
    nonisolated(unsafe) static var probe: ((String, SubtitleLook) -> Void)?
    #endif
    /// What is drawn: the saved look, or with "Wie im System" the one the system's caption settings give.
    private var look: SubtitleLook { saved.style == .system ? Self.systemLook(from: saved) : saved }
    nonisolated(unsafe) private var systemObserver: NSObjectProtocol?
    nonisolated(unsafe) private var observer: NSObjectProtocol?
    private var lastLine: (line: String?, styled: [ASSRun], bounds: CGRect, picture: CGRect)?

    /// "Use the file's subtitle style" is on: ASS / SSA cues (and SRT with colour or italic tags) are
    /// drawn in what the file says, the saved look only fills what the file leaves open. Off: the saved
    /// look for everything.
    var keepsFileStyle: Bool { saved.keepFileStyle }

    private var pictures: [CALayer] = []
    private var picturesShown: [Int] = []
    private var picturesIn: (CGRect, CGRect)?
    private var lastImages: (images: [(id: Int, cgImage: CGImage, position: CGRect, canvas: CGSize)], bounds: CGRect, picture: CGRect)?

    /// **The scale of the screen the picture is on** (set by the player view from its window or trait collection).
    /// Text and bitmaps are drawn at this scale and placed on whole device pixels, so a line is never rasterised at
    /// 1x and stretched, and no letter edge sits on half a pixel. Unset: the main screen.
    var displayScale: CGFloat? {
        didSet {
            guard displayScale != oldValue else { return }
            shown = nil
            shownRuns = []
            shownIn = nil
            picturesShown = []
            picturesIn = nil
            if let last = lastImages { show(images: last.images, in: last.bounds, picture: last.picture) }
            if let last = lastLine { show(last.line, styled: last.styled, in: last.bounds, picture: last.picture) }
        }
    }
    private var scale: CGFloat { displayScale ?? Self.scale }
    private func pixel(_ value: CGFloat) -> CGFloat { (value * scale).rounded() / scale }

    // MARK: Position (the reference for every platform)

    /// **Distance of the text from the bottom edge of the picture: 16 pt, and with "raised" 7 % of the picture
    /// height more.** Apple's value; Android, Windows and Linux follow it (contract `subtitles.md`).
    static let bottomMargin: CGFloat = 16
    static let raisedShare: CGFloat = 0.07
    static func margin(raised: Bool, pictureHeight: CGFloat) -> CGFloat {
        bottomMargin + (raised ? pictureHeight * raisedShare : 0)
    }

    // MARK: Lift above the controls

    /// How far the subtitles are raised right now (points). Moves the whole layer's content, text and pictures alike,
    /// through `sublayerTransform`, so the frames the lines are laid out in stay as they are.
    private(set) var lift: CGFloat = 0

    /// The lowest edge of what is drawn now, in the layer's own coordinates (before the lift); `nil` when nothing shows.
    var contentBottom: CGFloat? {
        var edges: [CGFloat] = []
        if !text.isHidden, shown != nil { edges.append(text.frame.maxY) }
        edges += pictures.filter { !$0.isHidden && $0.contents != nil }.map(\.frame.maxY)
        return edges.max()
    }

    /// **The raise that keeps the lowest line above the controls.** `controlsTop` is where the bottom controls start (their
    /// measured top edge), `spacing` the gap kept between them and the subtitles. Zero when the subtitles are clear already.
    static func lift(contentBottom: CGFloat, controlsTop: CGFloat, spacing: CGFloat) -> CGFloat {
        max(0, contentBottom - (controlsTop - spacing))
    }

    /// Moves the content to `value` points up. With a `spring` it runs on the controls' own curve (the same spring the
    /// controls fade with, so both move as one); without, at once. A running move is taken over from where it stands.
    func setLift(_ value: CGFloat, spring: Spring?) {
        guard abs(value - lift) > 0.01 else { return }
        let from = (layer.presentation() ?? layer).value(forKeyPath: "sublayerTransform.translation.y") as? CGFloat ?? 0
        lift = value
        #if canImport(UIKit)
        let to = -value
        #else
        let to = value
        #endif
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        layer.sublayerTransform = CATransform3DMakeTranslation(0, to, 0)
        CATransaction.commit()
        layer.removeAnimation(forKey: "lift")
        guard let spring else { return }
        let move = CASpringAnimation(keyPath: "sublayerTransform.translation.y")
        move.mass = spring.mass
        move.stiffness = spring.stiffness
        move.damping = spring.damping
        move.fromValue = from
        move.toValue = to
        move.duration = move.settlingDuration
        layer.add(move, forKey: "lift")
    }

    /// **Picture subtitles (PGS, DVD, DVB)**: the engine hands over rendered bitmaps with a
    /// position normalised against the subtitle canvas. The canvas is mapped width-aligned and
    /// centred onto the video rect, so a cue lands where the disc authored it.
    func show(images: [(id: Int, cgImage: CGImage, position: CGRect, canvas: CGSize)], in bounds: CGRect, picture: CGRect) {
        let ids = images.map(\.id)
        lastImages = (images, bounds, picture)
        if ids == picturesShown, let picturesIn, picturesIn.0 == bounds, picturesIn.1 == picture { return }
        layer.frame = bounds
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }
        picturesShown = ids
        picturesIn = (bounds, picture)
        let video = picture.isEmpty ? bounds : picture
        while pictures.count < images.count {
            let bitmap = CALayer()
            // Smooth both ways: a cue authored for a 1080p canvas is scaled down on a phone and up on a 4K screen.
            bitmap.magnificationFilter = .linear
            bitmap.minificationFilter = .trilinear
            layer.addSublayer(bitmap)
            pictures.append(bitmap)
        }
        for (position, bitmap) in pictures.enumerated() {
            guard position < images.count, video.width > 1, video.height > 1 else { bitmap.isHidden = true; continue }
            let image = images[position]
            let canvas = image.canvas.width > 1 && image.canvas.height > 1
                ? image.canvas : CGSize(width: video.width, height: video.height)
            let fit = video.width / canvas.width
            let canvasHeight = canvas.height * fit
            let top = (video.height - canvasHeight) / 2
            let width = image.position.width * canvas.width * fit
            let height = image.position.height * canvas.height * fit
            let x = video.minX + image.position.minX * canvas.width * fit
            let offset = top + image.position.minY * canvasHeight
            #if canImport(UIKit)
            let y = video.minY + offset
            #else
            let y = video.maxY - offset - height
            #endif
            bitmap.contents = image.cgImage
            bitmap.contentsScale = scale
            bitmap.frame = CGRect(x: pixel(x), y: pixel(y), width: max(1 / scale, pixel(width)), height: max(1 / scale, pixel(height)))
            bitmap.isHidden = false
        }
    }

    init(look: SubtitleLook? = nil) {
        self.saved = look ?? SubtitleStyle.look
        if look == nil {
            var seen = UserDefaults.standard.data(forKey: "utAussehen")
            observer = NotificationCenter.default.addObserver(forName: UserDefaults.didChangeNotification,
                                                              object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated {
                    let now = UserDefaults.standard.data(forKey: "utAussehen")
                    guard now != seen else { return }
                    seen = now
                    self?.apply(look: SubtitleLook.read(now))
                }
            }
        }
        boxLayer.fillColor = CGColor(gray: 0, alpha: 1)
        boxLayer.isHidden = true
        windowLayer.isHidden = true
        layer.addSublayer(windowLayer)
        layer.addSublayer(boxLayer)
        systemObserver = NotificationCenter.default.addObserver(
            forName: Notification.Name(kMACaptionAppearanceSettingsChangedNotification as String), object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.saved.style == .system else { return }
                self.shown = nil
                if let last = self.lastLine { self.show(last.line, styled: last.styled, in: last.bounds, picture: last.picture) }
            }
        }
        for part in [text, fill] {
            part.alignmentMode = .center
            part.isWrapped = true
            part.truncationMode = .none
            part.isHidden = true
            layer.addSublayer(part)
        }
        layer.isHidden = false
        #if DEBUG
        Self.probe?("made", self.saved)
        #endif
    }

    /// A new saved look: drawn at once, the line on screen too.
    func apply(look new: SubtitleLook) {
        guard new != saved else { return }
        saved = new
        shown = nil
        shownRuns = []
        shownIn = nil
        picturesShown = []
        picturesIn = nil
        if let last = lastLine { show(last.line, styled: last.styled, in: last.bounds, picture: last.picture) }
    }

    deinit {
        if let observer { NotificationCenter.default.removeObserver(observer) }
        if let systemObserver { NotificationCenter.default.removeObserver(systemObserver) }
    }

    /// `picture` is where the video really is inside the layer (`AVPlayerLayer.videoRect`).
    /// `styled` are the pieces of the line with the look the file gave them (empty: the saved look; the
    /// text of the pieces is then `line`).
    func show(_ line: String?, styled: [ASSRun] = [], in bounds: CGRect, picture: CGRect) {
        // Called ten times a second: the same line in the same place costs nothing.
        if shown == line, shownRuns == styled, let shownIn, shownIn.0 == bounds, shownIn.1 == picture { return }
        lastLine = (line, styled, bounds, picture)
        layer.frame = bounds
        guard let line, !line.isEmpty else {
            text.isHidden = true
            fill.isHidden = true
            boxLayer.isHidden = true
            windowLayer.isHidden = true
            shown = nil
            shownRuns = []
            shownIn = nil
            return
        }
        let look = self.look
        let visible = (picture.isEmpty ? bounds : picture.intersection(bounds))
        guard visible.width > 1, visible.height > 1 else { return }
        let system: SystemCaption? = saved.style == .system ? SystemCaption.current() : nil
        var normal = look
        normal.size = .normal
        let size = visible.height * 0.0625 * CGFloat(SubtitleStyle.size(for: system == nil ? look : normal)) * (system?.relativeSize ?? 1)
        let runs = SubtitleScript.runs(in: line)
        let strongest = SubtitleScript.strongest(in: runs)
        let (string, fillString) = Self.strings(line, runs: runs, look: look, size: size, styled: styled, system: system)
        let room = CGSize(width: visible.width * 0.9, height: visible.height * 0.6)
        let box = string.boundingRect(with: room, options: [.usesLineFragmentOrigin, .usesFontLeading], context: nil).integral
        let margin = Self.margin(raised: look.position == .raised, pictureHeight: visible.height)
        let width = min(room.width, box.width + size)
        let frame: CGRect
        #if canImport(UIKit)
        frame = CGRect(x: pixel(visible.midX - width / 2), y: pixel(visible.maxY - margin - box.height),
                       width: pixel(width), height: box.height)
        #else
        // AppKit layers have their origin at the bottom.
        frame = CGRect(x: pixel(visible.midX - width / 2), y: pixel(visible.minY + margin),
                       width: pixel(width), height: box.height)
        #endif
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        text.contentsScale = scale
        text.frame = frame
        text.string = string
        fill.contentsScale = scale
        fill.frame = frame
        fill.string = fillString
        fill.isHidden = fillString == nil
        // One shadow per layer: a line with a connected or dense script gets the calmer one as a whole.
        // The file's shadow (its first piece decides, one layer has one shadow) replaces the saved one.
        if let first = styled.first, let depth = first.shadowEm {
            let colour = first.back ?? SubtitleColour(rgb: 0)
            text.shadowColor = Self.cgColor(colour, opacity: 1)
            text.shadowOpacity = depth > 0 ? Float(colour.opacity * strongest.shadowScale) : 0
            text.shadowRadius = size * strongest.shadowBlur
            let down = size * min(depth, 0.2)
            #if canImport(UIKit)
            text.shadowOffset = CGSize(width: down, height: down)
            #else
            text.shadowOffset = CGSize(width: down, height: -down)
            #endif
        } else {
            text.shadowColor = CGColor(gray: 0, alpha: 1)
            text.shadowOpacity = look.shadow ? Float(0.63 * strongest.shadowScale) : 0
            text.shadowRadius = size * strongest.shadowBlur
            #if canImport(UIKit)
            text.shadowOffset = CGSize(width: 0, height: size * 0.04 * (strongest == .plain ? 1 : 0.6))
            #else
            text.shadowOffset = CGSize(width: 0, height: -size * 0.04 * (strongest == .plain ? 1 : 0.6))
            #endif
        }
        if let first = styled.first, first.borderStyle == 3 {
            // ASS "opaque box": the box is the outline colour.
            let fileBox = first.outline ?? SubtitleColour(rgb: 0, opacity: 0.63)
            text.backgroundColor = Self.cgColor(fileBox, opacity: 1)
            boxLayer.isHidden = true
        } else {
            text.backgroundColor = nil
            if let system {
                // **What the system draws** with the caption settings: the window behind all lines (its colour, opacity and
                // corner radius) and, on top of it, the colour behind the letters (one outline, no seam).
                windowLayer.frame = frame
                if let window = system.window {
                    let pad = size * 0.4
                    windowLayer.path = CGPath(roundedRect: CGRect(x: -pad, y: -pad / 2, width: frame.width + 2 * pad, height: frame.height + pad),
                                              cornerWidth: system.cornerRadius, cornerHeight: system.cornerRadius, transform: nil)
                    windowLayer.fillColor = window
                    windowLayer.isHidden = false
                } else {
                    windowLayer.isHidden = true
                }
                if let behind = system.background {
                    boxLayer.frame = frame
                    boxLayer.path = Self.boxPath(string, size: size, width: frame.width, height: frame.height)
                    boxLayer.fillColor = behind
                    boxLayer.opacity = 1
                    boxLayer.isHidden = false
                } else {
                    boxLayer.isHidden = true
                }
            } else if look.background {
                windowLayer.isHidden = true
                boxLayer.frame = frame
                boxLayer.path = Self.boxPath(string, size: size, width: frame.width, height: frame.height)
                boxLayer.fillColor = CGColor(gray: 0, alpha: 1)
                boxLayer.opacity = Float(look.boxOpacity.alpha) / 255
                boxLayer.isHidden = false
            } else {
                windowLayer.isHidden = true
                boxLayer.isHidden = true
            }
        }
        text.isHidden = false
        CATransaction.commit()
        shown = line
        shownRuns = styled
        shownIn = (bounds, picture)
    }

    /// **The box behind the text as one path** in the layer's own coordinates: the lines' rectangles joined into ONE outline
    /// (no gap, no seam), every corner round, the outer ones and the inner step where two lines differ in width.
    private static func boxPath(_ string: NSAttributedString, size: CGFloat, width: CGFloat, height: CGFloat) -> CGPath {
        // **The lines as CoreText sets them**, the same engine `CATextLayer` draws with: per line the real baseline, ascent and
        // descent and where its text starts, so the box sits on the text and not on a guess of the line height.
        let framesetter = CTFramesetterCreateWithAttributedString(string)
        // The frame is taller than the text on purpose: a CTFrame keeps only the lines that fit, and `height` comes from another
        // measure (`boundingRect`, with the font's leading), so a frame cut to it could drop the last line, and the box with it.
        let room = height + size * 20
        let frame = CTFramesetterCreateFrame(framesetter, CFRange(location: 0, length: 0),
                                             CGPath(rect: CGRect(x: 0, y: 0, width: width, height: room), transform: nil), nil)
        let lines = CTFrameGetLines(frame) as! [CTLine]
        var origins = [CGPoint](repeating: .zero, count: lines.count)
        CTFrameGetLineOrigins(frame, CFRange(location: 0, length: 0), &origins)
        var rects: [CGRect] = []
        for (line, origin) in zip(lines, origins) {
            var ascent: CGFloat = 0, descent: CGFloat = 0, leading: CGFloat = 0
            let text = CGFloat(CTLineGetTypographicBounds(line, &ascent, &descent, &leading))
            let left = CGFloat(CTLineGetPenOffsetForFlush(line, 0.5, Double(width)))
            let baseline = room - origin.y
            rects.append(CGRect(x: left, y: baseline - ascent, width: text, height: ascent + descent))
        }
        let path = SubtitleBox.path(lines: rects, size: size)
        #if canImport(UIKit)
        return path
        #else
        // AppKit layers have their origin at the bottom.
        var flip = CGAffineTransform(a: 1, b: 0, c: 0, d: -1, tx: 0, ty: height)
        return path.copy(using: &flip) ?? path
        #endif
    }

    /// **"Wie im System":** the look the system's caption settings give, as the nearest of our steps (size, colour, edge,
    /// box); the position stays the saved one.
    static func systemLook(from saved: SubtitleLook) -> SubtitleLook {
        var look = saved
        let relative = MACaptionAppearanceGetRelativeCharacterSize(.user, nil)
        look.size = relative < 0.9 ? .small : relative < 1.15 ? .normal : relative < 1.4 ? .large : .huge
        let colour = MACaptionAppearanceCopyForegroundColor(.user, nil).takeRetainedValue()
        if let space = CGColorSpace(name: CGColorSpace.sRGB),
           let converted = colour.converted(to: space, intent: .defaultIntent, options: nil),
           let rgb = converted.components, rgb.count >= 3 {
            let red = rgb[0], green = rgb[1], blue = rgb[2]
            let mean = (red + green + blue) / 3
            if red > 0.8 && green > 0.8 && blue < 0.6 {
                look.colour = .yellow
            } else if mean < 0.85 {
                look.colour = .grey
            } else {
                look.colour = .white
            }
        }
        switch MACaptionAppearanceGetTextEdgeStyle(.user, nil) {
        case .none: look.outline = .off; look.shadow = false
        case .dropShadow: look.outline = .off; look.shadow = true
        default: look.outline = .normal; look.shadow = false
        }
        let opacity = MACaptionAppearanceGetBackgroundOpacity(.user, nil)
        look.background = opacity > 0.05
        look.boxOpacity = opacity < 0.45 ? .light : opacity < 0.8 ? .medium : .strong
        return look
    }

    private static func cgColor(_ colour: SubtitleColour, opacity: CGFloat) -> CGColor {
        CGColor(srgbRed: CGFloat(colour.red) / 255, green: CGFloat(colour.green) / 255, blue: CGFloat(colour.blue) / 255,
                alpha: CGFloat(colour.opacity) * opacity)
    }

    private static var scale: CGFloat {
        #if canImport(UIKit)
        // No trait collection outside a layout pass: the main screen is what the host sits on.
        UITraitCollection.current.displayScale > 0 ? UITraitCollection.current.displayScale
            : max(UIScreen.main.scale, 2)
        #else
        NSScreen.main?.backingScaleFactor ?? 2
        #endif
    }

    /// **The two strings of a line.** The first is the outline only (stroke, no fill), the second draws all
    /// letters on top of it, so the outline can never eat the letter. Runs of connected or dense scripts get
    /// a thinner outline. No outline: one string, no second layer.
    /// `styled` are the pieces the file gave their own look (its text is `line`); without them the line
    /// is one piece in the saved look.
    static func strings(_ line: String, runs: [SubtitleScript.Run], look: SubtitleLook, size: CGFloat,
                        styled: [ASSRun] = [], system: SystemCaption? = nil)
        -> (outline: NSAttributedString, fill: NSAttributedString?) {
        let outline: NSMutableAttributedString
        if styled.isEmpty {
            outline = NSMutableAttributedString(string: line, attributes: attributes(look: look, size: size, system: system))
        } else {
            outline = NSMutableAttributedString()
            for run in styled {
                outline.append(NSAttributedString(string: run.text, attributes: attributes(look: look, size: size, run: run, system: system)))
            }
        }
        // Without an outline there is nothing to keep out of the letters: one layer, as always.
        var outlined = false
        outline.enumerateAttribute(.strokeWidth, in: NSRange(location: 0, length: outline.length)) { value, _, stop in
            if value != nil { outlined = true; stop.pointee = true }
        }
        // **The outline lies outside the letter** (as VLC and libass draw it), for the saved look and the file's:
        // stroke only in the first string, the letters in a second layer on top. A stroke centred on the
        // letter's edge and painted over it (the old Latin look) ate half the stroke width out of every letter:
        // thin letters inside a thick outline.
        let letters = NSMutableAttributedString(attributedString: outline)
        let whole = NSRange(location: 0, length: letters.length)
        letters.removeAttribute(.strokeWidth, range: whole)
        letters.removeAttribute(.strokeColor, range: whole)
        for run in runs where run.density != .plain {
            var pieces: [(NSRange, Double)] = []
            outline.enumerateAttribute(.strokeWidth, in: run.range) { value, range, _ in
                if let width = value as? Double { pieces.append((range, abs(width))) }
            }
            for (range, legacy) in pieces {
                outline.addAttribute(.strokeWidth, value: legacy * run.density.outlineScale, range: range)
            }
        }
        return (outline, letters)
    }

    private static var clear: Any {
        #if canImport(UIKit)
        UIColor.clear
        #else
        NSColor.clear
        #endif
    }

    /// Bold and italic of a piece. Inter ships here in one weight and no italic cut: bold only where the
    /// family has one, italic as a slant of the same glyphs (what the system does for a font without one).
    private static func styled(_ font: PlatformFont, run: ASSRun?) -> PlatformFont {
        guard let run, run.bold == true || run.italic == true else { return font }
        var ct: CTFont = font
        if run.bold == true,
           let bold = CTFontCreateCopyWithSymbolicTraits(ct, CTFontGetSize(ct), nil, .traitBold, .traitBold) {
            ct = bold
        }
        if run.italic == true {
            var slant = CGAffineTransform(a: 1, b: 0, c: 0.2126, d: 1, tx: 0, ty: 0)   // 12 degrees
            ct = CTFontCreateCopyWithAttributes(ct, CTFontGetSize(ct), &slant, nil)
        }
        return unsafeBitCast(ct, to: PlatformFont.self)
    }

    private static func attributes(look: SubtitleLook, size: CGFloat, run: ASSRun? = nil, system: SystemCaption? = nil)
        -> [NSAttributedString.Key: Any] {
        let rgb = look.colour.rgb
        // The file's fill colour (with its opacity) wins when it gave one.
        let colour: CGColor
        if let file = run?.primary {
            colour = cgColor(file, opacity: 1)
        } else {
            // sRGB, not the device-independent "generic" space CGColor(red:...) uses on the Mac (it shifted yellow
            // and made the grey lighter than the design's).
            colour = CGColor(srgbRed: CGFloat((rgb >> 16) & 0xFF) / 255, green: CGFloat((rgb >> 8) & 0xFF) / 255,
                             blue: CGFloat(rgb & 0xFF) / 255, alpha: 1)
        }
        let style = NSMutableParagraphStyle()
        style.alignment = .center
        #if canImport(UIKit)
        var font = UIFont(name: SubtitleStyle.fontName, size: size) ?? UIFont.systemFont(ofSize: size, weight: .semibold)
        font = styled(font, run: run)
        let fill = UIColor(cgColor: colour)
        // lint-components: allow data colour: the subtitle outline default
        var stroke = UIColor(white: 0, alpha: 0.9)
        #else
        var font = NSFont(name: SubtitleStyle.fontName, size: size) ?? NSFont.systemFont(ofSize: size, weight: .semibold)
        font = styled(font, run: run)
        let fill = NSColor(cgColor: colour) ?? .white
        var stroke = NSColor(white: 0, alpha: 0.9)
        #endif
        var attributes: [NSAttributedString.Key: Any] = [
            .font: font, .foregroundColor: fill, .paragraphStyle: style,
        ]
        // "Wie im System": the system's own face and letter colour (a file's colour for a piece still wins).
        if let system, run?.primary == nil {
            if let face = system.font(size: size) { attributes[.font] = face }
            #if canImport(UIKit)
            attributes[.foregroundColor] = UIColor(cgColor: system.foreground)
            #else
            attributes[.foregroundColor] = NSColor(cgColor: system.foreground) ?? .white
            #endif
        }
        // Thickness in percent of the font height: the file's (outline pixels / its font size) or the saved one.
        var thickness = Double(look.outline.thickness)
        if let file = run, let em = file.outlineEm {
            thickness = file.borderStyle == 3 ? 0 : min(em * 100, 8)
            if let edge = file.outline {
                if edge.opacity <= 0.01 { thickness = 0 }
                #if canImport(UIKit)
                stroke = UIColor(cgColor: cgColor(edge, opacity: 1))
                #else
                stroke = NSColor(cgColor: cgColor(edge, opacity: 1)) ?? stroke
                #endif
            }
        }
        if thickness > 0.05 {
            // Percent of the font size, centred on the edge, so the visible outline (outside the letter) is
            // about half of it. Positive: stroke only; the letters come from the layer on top (see `strings`).
            attributes[.strokeColor] = stroke
            attributes[.strokeWidth] = thickness * 2
        }
        return attributes
    }
}


// MARK: - The caption box

/// **One surface behind all lines of a caption** (variant B of the subtitle design): the lines' rectangles, each a little wider
/// than its text, stacked without a gap and joined into one outline whose corners are all round, the outer ones and the inner
/// step where a line is shorter than its neighbour. Filled once, so the colour is even everywhere.
enum SubtitleBox {
    /// `lines`: per line the used rectangle (x and width of the text, y and height of the line), top to bottom, touching.
    static func path(lines: [CGRect], size: CGFloat) -> CGPath {
        guard !lines.isEmpty else { return CGMutablePath() }
        let sideways = size * 0.3, vertical = size * 0.1, radius = size * 0.3
        // Each line's span, wider by the padding. Two nearly equal spans become one, so no sliver of a step is left.
        var spans = lines.map { (min: $0.minX - sideways, max: $0.maxX + sideways) }
        for i in 1..<max(spans.count, 1) where i < spans.count {
            if abs(spans[i].min - spans[i - 1].min) < size * 0.15 { let v = min(spans[i].min, spans[i - 1].min); spans[i].min = v; spans[i - 1].min = v }
            if abs(spans[i].max - spans[i - 1].max) < size * 0.15 { let v = max(spans[i].max, spans[i - 1].max); spans[i].max = v; spans[i - 1].max = v }
        }
        var top = lines.map(\.minY), bottom = lines.map(\.maxY)
        // A gap between two lines (the font's line spacing) is shared: each box grows half of it, so they touch exactly.
        for i in 1..<max(lines.count, 1) where i < lines.count {
            let gap = top[i] - bottom[i - 1]
            if gap > 0 { bottom[i - 1] += gap / 2; top[i] -= gap / 2 }
            else if gap < 0 { let middle = (top[i] + bottom[i - 1]) / 2; bottom[i - 1] = middle; top[i] = middle }
        }
        top[0] -= vertical
        bottom[bottom.count - 1] += vertical
        // Outline clockwise: down the right side, up the left side.
        var points: [CGPoint] = []
        for i in lines.indices {
            if i == 0 { points.append(CGPoint(x: spans[0].max, y: top[0])) }
            points.append(CGPoint(x: spans[i].max, y: bottom[i]))
            if i + 1 < lines.count { points.append(CGPoint(x: spans[i + 1].max, y: bottom[i])) }
        }
        for i in lines.indices.reversed() {
            points.append(CGPoint(x: spans[i].min, y: bottom[i]))
            points.append(CGPoint(x: spans[i].min, y: top[i]))
            if i > 0 { points.append(CGPoint(x: spans[i - 1].min, y: top[i])) }
        }
        // Drop repeated points and points in the middle of a straight run.
        var clean: [CGPoint] = []
        for point in points where clean.last.map({ abs($0.x - point.x) > 0.01 || abs($0.y - point.y) > 0.01 }) ?? true { clean.append(point) }
        if let first = clean.first, let last = clean.last, abs(first.x - last.x) < 0.01, abs(first.y - last.y) < 0.01 { clean.removeLast() }
        var corners: [CGPoint] = []
        for (i, point) in clean.enumerated() {
            let before = clean[(i + clean.count - 1) % clean.count], after = clean[(i + 1) % clean.count]
            let straight = (abs(before.x - point.x) < 0.01 && abs(after.x - point.x) < 0.01)
                || (abs(before.y - point.y) < 0.01 && abs(after.y - point.y) < 0.01)
            if !straight { corners.append(point) }
        }
        let path = CGMutablePath()
        guard corners.count >= 3 else { return path }
        func length(_ a: CGPoint, _ b: CGPoint) -> CGFloat { hypot(a.x - b.x, a.y - b.y) }
        func toward(_ a: CGPoint, _ b: CGPoint, _ d: CGFloat) -> CGPoint {
            let l = length(a, b)
            return l == 0 ? a : CGPoint(x: a.x + (b.x - a.x) * d / l, y: a.y + (b.y - a.y) * d / l)
        }
        // Start in the middle of the edge from the last corner to the first, then round each corner in turn.
        let last = corners[corners.count - 1]
        path.move(to: toward(last, corners[0], length(last, corners[0]) / 2))
        for (i, corner) in corners.enumerated() {
            let next = corners[(i + 1) % corners.count], before = corners[(i + corners.count - 1) % corners.count]
            let r = min(radius, length(before, corner) / 2, length(corner, next) / 2)
            path.addArc(tangent1End: corner, tangent2End: next, radius: r)
        }
        path.closeSubpath()
        return path
    }
}


// MARK: - The system's caption settings

/// **Everything the user set under Accessibility → Subtitles & Captioning**, read as it is (not as the nearest of our steps):
/// letter colour and opacity, the colour behind the letters, the window behind the whole caption with its corner radius,
/// the face and the relative size.
struct SystemCaption {
    var foreground: CGColor
    var background: CGColor?
    var window: CGColor?
    var cornerRadius: CGFloat
    var relativeSize: CGFloat
    var descriptor: CTFontDescriptor?

    static func current() -> SystemCaption {
        func colour(_ copy: Unmanaged<CGColor>, opacity: CGFloat) -> CGColor {
            let raw = copy.takeRetainedValue()
            let space = CGColorSpace(name: CGColorSpace.sRGB)!
            let converted = raw.converted(to: space, intent: .defaultIntent, options: nil) ?? raw
            return converted.copy(alpha: opacity) ?? converted
        }
        let foregroundOpacity = MACaptionAppearanceGetForegroundOpacity(.user, nil)
        let backgroundOpacity = MACaptionAppearanceGetBackgroundOpacity(.user, nil)
        let windowOpacity = MACaptionAppearanceGetWindowOpacity(.user, nil)
        var descriptor: CTFontDescriptor?
        descriptor = MACaptionAppearanceCopyFontDescriptorForStyle(.user, nil, .default).takeRetainedValue()
        return SystemCaption(
            foreground: colour(MACaptionAppearanceCopyForegroundColor(.user, nil), opacity: foregroundOpacity),
            background: backgroundOpacity > 0.02 ? colour(MACaptionAppearanceCopyBackgroundColor(.user, nil), opacity: backgroundOpacity) : nil,
            window: windowOpacity > 0.02 ? colour(MACaptionAppearanceCopyWindowColor(.user, nil), opacity: windowOpacity) : nil,
            cornerRadius: max(0, MACaptionAppearanceGetWindowRoundedCornerRadius(.user, nil)),
            relativeSize: max(0.5, MACaptionAppearanceGetRelativeCharacterSize(.user, nil)),
            descriptor: descriptor)
    }

    #if canImport(UIKit)
    func font(size: CGFloat) -> UIFont? {
        descriptor.map { unsafeBitCast(CTFontCreateWithFontDescriptor($0, size, nil), to: UIFont.self) }
    }
    #else
    func font(size: CGFloat) -> NSFont? {
        descriptor.map { unsafeBitCast(CTFontCreateWithFontDescriptor($0, size, nil), to: NSFont.self) }
    }
    #endif
}
