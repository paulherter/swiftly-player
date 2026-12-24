import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **Einstellungen > DroppedNeedle**: the server address (typed once), then the app signs in by itself with the Jellyfin
/// account, the way the Player does for Seerr. The password is asked only when this device does not have it (the account
/// signed in before DroppedNeedle existed); it stays in the Keychain on this device. Only Jellyfin accounts get this row.
struct DroppedNeedleSettingsScreen: View {
    /// A product name and the start of an address: the same in every language.
    private static let product = "DroppedNeedle"
    private static let addressStart = "https://"
    @Environment(\.dismiss) private var back
    @Environment(\.horizontalSizeClass) private var sizeClass
    private let session = AppCore.shared.session
    @State private var address = ""
    @State private var password = ""
    @FocusState private var focus: SignInField?

    private var dropped: DroppedNeedleModel { session.dropped }

    var body: some View {
        let part = dropped.part
        let needsPassword = part.connection == .noPassword
        let canSend = needsPassword ? !password.isEmpty : !address.trimmingCharacters(in: .whitespaces).isEmpty
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {   // token-lint: allow settings page rhythm, as the Player's
                Text("Meldet sich mit deinem Jellyfin-Konto an.")
                    .growing(Theme.bodyStep)
                    .foregroundStyle(Theme.fontQuiet)
                MusicField(label: String(localized: "Server-Adresse"), text: $address, kind: .address, focus: $focus,
                           placeholder: Self.addressStart, submit: connect)
                if needsPassword {
                    Text("Gib dein Jellyfin-Passwort einmal ein. Es bleibt auf diesem Gerät.")
                        .growing(Theme.captionDefaultStep)
                        .foregroundStyle(Theme.fontQuiet)
                    MusicField(label: String(localized: "Passwort"), text: $password, kind: .password, focus: $focus, submit: sendPassword)
                }
                status(part)
                HStack(spacing: 12) {   // token-lint: allow button gap
                    Button { if needsPassword { sendPassword() } else { connect() } } label: { Text("Verbinden") }
                        .buttonStyle(PrimaryButtonStyle(stretches: false))
                        .disabled(!canSend)
                    if part.server != nil {
                        Button { dropped.clearServer(); address = "" } label: { Text("Trennen").foregroundStyle(Theme.fontQuiet).frame(minHeight: 44) }   // token-lint: allow hit target
                            .buttonStyle(SwiftlyWashPressStyle(.dim))
                    }
                }
            }
            .padding(.horizontal, Theme.edgeSpacing)
            // Regular width (iPad): centred at the read width, as the other subpages.
            .musicReadColumn(wide: Theme.isWide(sizeClass))
            .padding(.top, 8)   // token-lint: allow under the subpage header
        }
        .scrollDismissesKeyboard(.interactively)
        .fadingUnderSubpageHeader(title: Self.product) { back() }
        .background(Theme.reason.ignoresSafeArea())
        .toolbar(.hidden, for: .navigationBar)
        .background(MusicSwipeBack())
        .onAppear { address = part.server ?? "" }
    }

    @ViewBuilder
    private func status(_ part: DnPart) -> some View {
        let words: (String, HolenTone)? = switch part.connection {
        case .notSetUp: nil
        case .connecting: (String(localized: "Verbinde …"), .quiet)
        case .connected: (String(localized: "Verbunden"), .accent)
        case .noPassword: nil
        case .unreachable: (String(localized: "DroppedNeedle antwortet gerade nicht."), .warning)
        case .rejected(let text): (text, .error)
        }
        if let words {
            Text(verbatim: words.0).growing(Theme.bodyStep).foregroundStyle(words.1.colour)
        }
    }

    private func connect() {
        focus = nil
        dropped.setServer(address.trimmingCharacters(in: .whitespaces))
    }

    private func sendPassword() {
        focus = nil
        session.savePassword(password)
        password = ""
    }
}

/// The row of Einstellungen that opens it (only for a Jellyfin account).
struct DroppedNeedleSettingsRow: View {
    private let dropped = AppCore.shared.session.dropped

    var body: some View {
        NavigationLink { DroppedNeedleSettingsScreen() } label: {
            SwiftlyRow(.navigation, symbol: "arrow.down.circle", title: Text(verbatim: "DroppedNeedle"),
                       under: Text("Fehlende Alben holen"), value: value)
        }
        .buttonStyle(Theme.PressRow())
    }

    private var value: String? {
        switch dropped.part.connection {
        case .connected: String(localized: "Verbunden")
        case .notSetUp: nil
        default: nil
        }
    }
}
