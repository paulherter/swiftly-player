import CoreGraphics
import ImageIO
import JellyfinKit
import SwiftUI

/// A measured, cropped logo, ready to draw.
struct TitleLogo: @unchecked Sendable {
    let image: CGImage
    let measurement: LogoMeasurement
    var dark: Bool { TitleMarksMetric.isDark(luminance: measurement.luminance) }
}

/// Fetches logos, trims the transparent border, measures (off the main path)
/// and caches the result per URL.
@MainActor
final class TitleLogoCache {
    static let shared = TitleLogoCache()
    private var known: [URL: TitleLogo] = [:]
    /// URLs without a usable logo, so not every appearance fetches again.
    private var empty: Set<URL> = []
    private var ongoing: [URL: Task<TitleLogo?, Never>] = [:]

    /// The name without the token: a held address and the real one are the same logo.
    private func name(_ url: URL) -> URL { URL(string: ImageKey.of(url)) ?? url }

    func available(_ url: URL) -> TitleLogo? { known[name(url)] }

    func load(_ url: URL) async -> TitleLogo? {
        let name = name(url)
        if let present = known[name] { return present }
        if empty.contains(name) { return nil }
        if let run = ongoing[name] { return await run.value }
        let run = Task<TitleLogo?, Never> {
            guard let (data, answer) = try? await URLSession.shared.data(for: .settled(url)),
                  (answer as? HTTPURLResponse)?.statusCode == 200 else { return nil }
            return await Task.detached(priority: .userInitiated) { Self.gauge(data) }.value
        }
        ongoing[name] = run
        let result = await run.value
        ongoing[name] = nil
        if let result { known[name] = result } else { empty.insert(name) }
        return result
    }

    /// Decode (800 px at most), read premultiplied RGBA, measure,
    /// crop to the opaque box.
    nonisolated private static func gauge(_ data: Data) -> TitleLogo? {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil),
              let raw = CGImageSourceCreateThumbnailAtIndex(source, 0, [
                  kCGImageSourceCreateThumbnailFromImageAlways: true,
                  kCGImageSourceCreateThumbnailWithTransform: true,
                  kCGImageSourceShouldCacheImmediately: true,
                  kCGImageSourceThumbnailMaxPixelSize: 800,
              ] as CFDictionary) else { return nil }
        let b = raw.width, h = raw.height
        var buffer = [UInt8](repeating: 0, count: b * h * 4)
        let drawn = buffer.withUnsafeMutableBytes { rohbytes -> Bool in
            guard let ctx = CGContext(data: rohbytes.baseAddress, width: b, height: h,
                                      bitsPerComponent: 8, bytesPerRow: b * 4,
                                      space: CGColorSpaceCreateDeviceRGB(),
                                      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
            else { return false }
            ctx.draw(raw, in: CGRect(x: 0, y: 0, width: b, height: h))
            return true
        }
        guard drawn,
              let m = TitleMarksMetric.measure(rgba: buffer, width: b, height: h),
              let toward = raw.cropping(to: CGRect(x: m.x, y: m.y, width: m.width, height: m.height))
        else { return nil }
        return TitleLogo(image: toward, measurement: m)
    }
}

/// A detail page title: the text - or, if "Title as logo" is on
/// (iPhone and iPad: Profile -> Appearance; Mac and TV likewise) and the
/// server has one, the logo.
///
/// The logo is cropped to the text edge and sized to the same visual weight
/// (`TitleMarksMetric`); mostly dark logos are lifted to a light version (brightness, halo).
/// Until cropping and measuring are done the text stays in place; if the fetch
/// fails, it stays. Off: plain text, no fetch.
///
/// The scale is the platform's title line (`row`: 28 on phone, tablet and
/// Mac, 56 on TV). Where the title sits in a block with fixed positions (Mac,
/// TV), the logo stays within that height - nothing below it moves.
struct TitleMark: View {
    /// How much room the title has.
    enum Space {
        /// Free-standing on the page: at most 70% of the screen width.
        case page
        /// In a column (wide header): at most 70% of its width,
        /// the text wraps to two lines.
        case column
        /// A title slot of fixed height: one line of text, the logo never taller.
        case compartment(height: CGFloat)
        /// A title slot that grows by one line for a long name (TV detail page); the logo keeps the slot's height.
        case wrapping(height: CGFloat)

        var isPage: Bool { if case .page = self { true } else { false } }
    }

    let title: String
    let logo: URL?
    let slot: Space

    @AppStorage("titelAlsLogo") private var asLogo = false
    @ScaledMetric private var row: CGFloat
    @Environment(\.arrivalFades) private var arrivalFades
    @State private var mark: TitleLogo?
    @State private var width: CGFloat = 0
    /// The fetch for this logo is over (it came, or it did not): only then the text may stand in for it.
    @State private var settled = false

    init(title: String, logo: URL?, row: CGFloat = 28, slot: Space = .page) {
        self.title = title
        self.logo = logo
        self.slot = slot
        _row = ScaledMetric(wrappedValue: row, relativeTo: .title)
    }

    var body: some View {
        if !asLogo || logo == nil {
            text
        } else {
            frameRect
                .onGeometryChange(for: CGFloat.self, of: { $0.size.width }) { width = $0 }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(title)
                .accessibilityAddTraits(.isHeader)
                .task(id: logo) {
                    guard let logo else { return }
                    if let present = TitleLogoCache.shared.available(logo) { mark = present; settled = true; return }
                    mark = nil
                    settled = false
                    let loaded = await TitleLogoCache.shared.load(logo)
                    withAnimation(.arrival(arrivalFades)) { mark = loaded; settled = true }
                }
        }
    }

    @ViewBuilder
    private var frameRect: some View {
        let content = ZStack(alignment: .leading) {
            // The text stays only as the fallback for a logo that does not come (or does not exist): while the logo is on its way
            // the slot is empty (it keeps the text's size), so the text does not flash before the logo.
            text.opacity(ready == nil && settled ? 1 : 0)
            if let ready {
                drawing(ready.0, ready.1)
                    .transition(.opacity)
            }
        }
        switch slot {
        case .page:
            content
                .frame(minHeight: row * 2, alignment: .bottomLeading)
                .containerRelativeFrame(.horizontal, alignment: .leading) { width, _ in width * 0.7 }
        case .column:
            content
                .frame(minHeight: row * 2, alignment: .bottomLeading)
                .frame(maxWidth: .infinity, alignment: .leading)
        case .compartment(let height):
            content
                .frame(maxWidth: .infinity, minHeight: height, maxHeight: height, alignment: .leading)
        case .wrapping(let height):
            content
                .frame(maxWidth: .infinity, minHeight: height, alignment: .leading)
        }
    }

    /// The size is only fixed once measurement and width are available.
    private var ready: (TitleLogo, CGSize)? {
        guard let mark, width > 0 else { return nil }
        var max: Double?
        var maxWidth = Double(width)
        switch slot {
        case .page: break
        case .column: maxWidth *= 0.7
        case .compartment(let height), .wrapping(let height): max = Double(height)
        }
        let g = TitleMarksMetric.size(pagesRatio: mark.measurement.pagesRatio,
                                        density: mark.measurement.density,
                                        row: Double(row), maxWidth: maxWidth,
                                        maxHeight: max)
        return (mark, CGSize(width: g.width, height: g.height))
    }

    @ViewBuilder
    private func drawing(_ mark: TitleLogo, _ size: CGSize) -> some View {
        let image = Image(decorative: mark.image, scale: 1).resizable()
        Group {
            if mark.dark {
                // **A dark logo is lifted, not turned into a white silhouette.** The silhouette threw away everything inside the
                // logo (an opaque ground became a white block, inner detail was lost). Lifting the brightness keeps the drawing
                // and its colours readable on the dark page; the soft halo separates the edge.
                image.brightness(0.8).shadow(color: .white.opacity(0.25), radius: 4)
            } else {
                image
            }
        }
        .frame(width: size.width, height: size.height)
    }

    /// The title's type. The Apple TV header (home and detail) is semibold, not bold: Apple's TV weight for a title
    /// (element-28 Änderungen 2).
    private static func titleFont(page: Bool) -> Font {
        #if os(tvOS)
        Theme.titleHero
        #else
        page ? Theme.titleLargeScaled : Theme.titleLarge
        #endif
    }

    @ViewBuilder
    private var text: some View {
        let t = Text(title)
            // On a page the title grows with the text under it; in a fixed compartment it keeps its size.
            .font(Self.titleFont(page: slot.isPage))
            .tracking(Theme.lockTitle)
            .foregroundStyle(Theme.font)
        switch slot {
        // Titles keep their step of the type ladder and end in "…"; a shrunk title read as a different level.
        case .page: t.lineLimit(3).truncationMode(.tail)
        case .column: t.lineLimit(2)
        case .compartment(let height):
            t.lineLimit(1)
                // A long title ends in "…" instead of pushing the page (shrinking to half broke the type ladder).
                .truncationMode(.tail)
                .frame(height: height, alignment: .leading)
        case .wrapping:
            // Two lines, then "…": a title is never cut to one line.
            t.lineLimit(2).truncationMode(.tail).fixedSize(horizontal: false, vertical: true)
        }
    }
}
