import CoreImage.CIFilterBuiltins
import JellyfinKit
import SwiftUI
import SwiftlyDesign

/// Rate, Discord, report a bug: as a code on TV. tvOS has no browser and no rating prompt, so the address is a QR code to scan with a phone, with a short form below to type. The addresses come from the package (`Community`).
enum CommunityTarget: String, Identifiable {
    case rate = "bewerten", discord, error = "fehler"
    var id: String { rawValue }

    var title: LocalizedStringKey {
        switch self {
        case .rate: "Swiftly bewerten"
        case .discord:  "Swiftly hat einen Discord"
        case .error:   "Fehler melden"
        }
    }

    var text: LocalizedStringKey {
        switch self {
        case .rate: "Scann den Code mit dem Handy, dann landest du direkt beim Bewerten im App Store."
        case .discord:  "Da kannst du Fragen stellen und Fehler melden. Neue Builds stehen da auch zuerst."
        case .error:   "Scann den Code mit dem Handy. Deine App-Version steht dann schon im Issue."
        }
    }

    var address: URL {
        switch self {
        case .rate: Community.appStoreRating
        case .discord:  Community.discord
        case .error:   Version.errorReport
        }
    }

    /// What stands under the code. The rating page is too long to type, so the code alone is enough there.
    var short: String? {
        switch self {
        case .rate: nil
        case .discord:  Community.discordShort
        case .error:   Community.errorShort
        }
    }
}

/// The one card for every "scan this with your phone" page: title, a line of text, the QR code, what to type below it.
struct CodeHost: View {
    let title: LocalizedStringKey
    let text: LocalizedStringKey
    /// Nil while the address is not there yet (or could not be made): the code place stays empty.
    let address: URL?
    var short: String?
    /// What VoiceOver says for the code; never the address itself.
    var label: LocalizedStringKey = "QR-Code"
    let close: () -> Void

    init(title: LocalizedStringKey, text: LocalizedStringKey, address: URL?, short: String? = nil,
         label: LocalizedStringKey = "QR-Code", close: @escaping () -> Void) {
        self.title = title
        self.text = text
        self.address = address
        self.short = short
        self.label = label
        self.close = close
    }

    /// A community page (rate, Discord, report a bug).
    init(target: CommunityTarget, close: @escaping () -> Void) {
        self.init(title: target.title, text: target.text, address: target.address, short: target.short, close: close)
    }

    var body: some View {
        ZStack {
            Theme.reason.ignoresSafeArea()
            VStack(spacing: 0) {
                Text(title)
                    .font(Theme.titleLarge)
                    .foregroundStyle(Theme.font)
                Text(text)
                    .font(Theme.body)
                    .foregroundStyle(Theme.fontQuiet)
                    .multilineTextAlignment(.center)
                    .frame(width: 1100)
                    .padding(.top, SwiftlyTokens.TV.Spacing.sm)
                // The place of the code is reserved while the address is not there, so nothing jumps when it arrives.
                ZStack {
                    if let address, let image = Self.code(address) {
                        Image(decorative: image, scale: 1)
                            .interpolation(.none)
                            .resizable()
                            .frame(width: 360, height: 360)
                            // The white border belongs to the code; without it a camera reads poorly on a dark ground.
                            .padding(SwiftlyTokens.TV.Spacing.md)
                            .background(Color.white, in: RoundedRectangle(cornerRadius: SwiftlyTVLook.button, style: .continuous))
                            // The label never carries the address: a log link holds a secret.
                            .accessibilityLabel(Text(label))
                            .accessibilityAddTraits(.isImage)
                            .transition(.opacity)
                    }
                }
                .frame(width: 360 + 2 * SwiftlyTokens.TV.Spacing.md, height: 360 + 2 * SwiftlyTokens.TV.Spacing.md)
                .animation(SwiftlyMotion.resolve(SwiftlyMotion.standard, reduceMotion: Theme.motionReduced), value: address)
                .padding(.top, SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.xs)
                if let short {
                    Text(verbatim: short)
                        .font(Theme.body)
                        .foregroundStyle(Theme.font)
                        .padding(.top, SwiftlyTokens.TV.Spacing.md)
                }
                Button("Zurück", action: close)
                    .buttonStyle(.tv())
                    .padding(.top, SwiftlyTokens.TV.Spacing.xl)
            }
        }
        .onExitCommand(perform: close)
    }

    /// The QR code as an image, one pixel per module; scaling up without smoothing, or the edges blur.
    static func code(_ address: URL) -> CGImage? {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(address.absoluteString.utf8)
        filter.correctionLevel = "M"
        guard let image = filter.outputImage else { return nil }
        return CIContext().createCGImage(image, from: image.extent)
    }
}
