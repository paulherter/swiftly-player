import JellyfinKit
import SwiftUI
import SwiftlyDesign

/// What the app adds to the package's one tile (`SwiftlyTile`): the user's colours and typeface, the image slot (the
/// app's loader), the wording of the marks. No view of its own: every tile on every platform is a `SwiftlyTile`.
enum AppTile {
    /// The size class of this build. iPad passes `.pad` itself (it knows its width class).
    static var size: SwiftlyTileSize {
        #if os(tvOS)
        .tv
        #elseif os(macOS)
        .mac
        #else
        .phone
        #endif
    }

    static func size(wide: Bool) -> SwiftlyTileSize {
        #if os(iOS)
        wide ? .pad : .phone
        #else
        size
        #endif
    }

    /// The user's look (accent and text tones follow the chosen look) in the app's typeface.
    static var look: SwiftlyTileLook {
        SwiftlyTileLook(title: Theme.font, titleQuiet: Theme.fontQuiet, subtitle: Theme.fontVeryQuiet,
                        accent: Theme.accent, surface: Theme.area,
                        typeface: SwiftlyTypeface(font: { Font.app(size: $0.size, weight: $0.weight.fontWeight) },
                                                  tracking: { AppFont.onest ? $0.tracking : 0 }))
    }

    /// The badge for a mark from `DisplayRules.tileMark`.
    static func badge(_ mark: TileMark?) -> SwiftlyTileBadge? {
        switch mark {
        case nil: nil
        case .watched?: .watched
        case .opened(let n)?: .text(String(localized: "\(n) offen"))
        case .seasons(let n)?: .text(n == 1 ? String(localized: "1 Staffel") : String(localized: "\(n) Staffeln"))
        }
    }

    /// What VoiceOver adds after the title: the mark and the progress in words (a drawing otherwise lost to speech).
    static func condition(mark: TileMark?, progress: Double?) -> String? {
        var parts: [String] = []
        switch mark {
        case nil: break
        case .watched?: parts.append(String(localized: "gesehen"))
        case .opened(let n)?: parts.append(String(localized: "\(n) offen"))
        case .seasons(let n)?: parts.append(n == 1 ? String(localized: "1 Staffel") : String(localized: "\(n) Staffeln"))
        }
        if let progress, progress >= 0.01 { parts.append(String(localized: "\(Int(progress * 100)) Prozent gesehen")) }
        return parts.isEmpty ? nil : parts.joined(separator: ", ")
    }
}

/// The picture slot of a tile: the app's image loader (`Picture`) in the tile's size, or the collection mosaic for a
/// collection without a cover. The tile clips and draws progress itself, so the picture asks for neither.
struct ItemImage: View {
    let url: URL?
    /// `nil` in a grid: the picture fills the tile's column. A fixed size there drew the phone's poster inside the wider
    /// iPad column, with the tile's dark surface around it (iPad 10.12.).
    let size: CGSize?
    /// Tried when `url` brings nothing (a title without a landscape still shows its poster, cropped).
    var fallback: URL?
    var symbolText: String?
    /// The title to put on a colour surface when there is no picture (search hits) instead of the symbol.
    var plate: String?
    var blur: String?
    var slot: ArrivalSlot?
    var mosaic: (model: AppModel, collection: ItemCollection, art: String)?

    var body: some View {
        if let mosaic {
            CollectionMosaic(model: mosaic.model, collection: mosaic.collection, art: mosaic.art)
        } else {
            Picture(url: url, width: size?.width, height: size?.height, corner: 0, blur: blur, slot: slot) {
                if let plate {
                    Picture(url: fallback, width: size?.width, height: size?.height, corner: 0) { PicturePlate(title: plate) }
                } else {
                    Picture(url: fallback, width: size?.width, height: size?.height, corner: 0, symbolText: symbolText)
                }
            }
        }
    }
}

extension SwiftlyTile where Content == ItemImage {
    /// A tile whose picture is loaded from `url` by the app's loader.
    init(mode: SwiftlyTileMode, size: SwiftlyTileSize = AppTile.size, url: URL?, fallback: URL? = nil, symbolText: String? = "film", titleOnSurface: Bool = false,
         blur: String? = nil, slot: ArrivalSlot? = nil,
         mosaic: (model: AppModel, collection: ItemCollection, art: String)? = nil,
         title: String, subtitle: String? = nil, progress: Double? = nil, mark: TileMark? = nil,
         watched: Bool = false, state: SwiftlyTileState = .normal, width: CGFloat? = nil, fills: Bool = false,
         subtitleLines: Int = 1, fixedLines: Bool = true, faded: Bool = false, showsCaption: Bool = true, fadesIn: Bool = false,
         corner: AnyView? = nil, leadingCorner: AnyView? = nil, accessibilityLabel: String? = nil, accessibilityValue: String? = nil,
         action: (() -> Void)? = nil, onHoverRest: (() -> Void)? = nil) {
        let edge = SwiftlyTileMetrics.picture(mode, size, width: width)
        self.init(mode: mode, size: size, title: title, subtitle: subtitle, progress: progress,
                  badge: AppTile.badge(mark), state: watched && state == .normal ? .watched : state, width: width,
                  fills: fills, look: AppTile.look, subtitleLines: subtitleLines, fixedLines: fixedLines, faded: faded,
                  showsCaption: showsCaption, fadesIn: fadesIn, corner: corner, leadingCorner: leadingCorner, accessibilityLabel: accessibilityLabel,
                  accessibilityValue: accessibilityValue ?? AppTile.condition(mark: mark, progress: progress),
                  action: action, onHoverRest: onHoverRest) {
            ItemImage(url: url, size: fills ? nil : edge, fallback: fallback, symbolText: symbolText, plate: titleOnSurface ? title : nil, blur: blur, slot: slot, mosaic: mosaic)
        }
    }
}

extension SwiftlyTile where Content == ItemImage {
    /// A person: round portrait, name and role centred (cast, "who watches").
    init(person image: URL?, name: String, role: String?) {
        self.init(mode: .person, url: image, symbolText: nil, title: name,
                  subtitle: role?.isEmpty == false ? role : nil,
                  accessibilityLabel: [name, role ?? ""].filter { !$0.isEmpty }.joined(separator: ", "))
    }
}
