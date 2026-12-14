import JellyfinKit
import SwiftlyDesign
import SwiftUI

/// **"Advanced" on the TV**: custom headers for a service in front of the server (issue
/// #4). The template is `Shared/AdvancedSection.swift`; this has the same rows
/// (``Kopfzeile``) with the TV's fields and buttons. Collapsed and empty by default so
/// nothing changes for anyone else. The value is hidden like a password.
struct TVAdvanced: View {
    @Binding var rows: [HeaderRow]
    var expanded = false
    /// The sign-in page's look (design LG-03): a centred quiet link in the accent colour and its own wording.
    var quiet = false
    /// The core's intro text of "Erweitert" (`LoginFlowState.headersIntro`); the built-in wording is the fallback.
    var intro: String?

    @State private var opened = false

    var body: some View {
        VStack(alignment: quiet ? .center : .leading, spacing: SwiftlyTokens.TV.Spacing.sm) {
            if !expanded {
                Button {
                    withAnimation(Theme.reveal) { opened.toggle() }
                } label: {
                    HStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                        Text("Erweitert")
                        Image(icon: opened ? "chevron.down" : "chevron.right")
                            .accessibilityHidden(true)
                    }
                }
                .buttonStyle(QuietOrThemed(quiet: quiet))
            }
            if opened || expanded { content }
        }
        .onAppear { if !rows.isEmpty { opened = true } }
    }

    private struct QuietOrThemed: ButtonStyle {  // lint-components: allow tv focus style, package tv mode pending
        let quiet: Bool
        @ViewBuilder func makeBody(configuration: Configuration) -> some View {
            if quiet { TVQuietLinkStyle().makeBody(configuration: configuration) } else { SwiftlyButtonStyle.tv().makeBody(configuration: configuration) }
        }
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.sm) {
            Text(verbatim: intro ?? String(localized: quiet ? "Nur nötig, wenn vor deinem Server noch ein Dienst sitzt, etwa Cloudflare Access, Authelia oder Pangolin. Swiftly schickt die Header nur an diese Adresse." : "Für einen Dienst vor deinem Server, etwa Cloudflare Access, Authelia oder Pangolin. Swiftly schickt die Header nur an diese Adresse."))
                .font(Theme.small)
                .foregroundStyle(Theme.fontVeryQuiet)
                .fixedSize(horizontal: false, vertical: true)

            ForEach($rows) { $row in
                VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                    HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                        InputField(placeholder: "Header-Name", text: $row.name)
                        InputField(placeholder: "Wert", text: $row.value, safe: true)
                        Button {
                            rows.removeAll { $0.id == row.id }
                        } label: {
                            Image(icon: "minus")
                        }
                        .buttonStyle(.tv(onlySymbol: true))
                        .accessibilityLabel(Text("Entfernen"))
                    }
                    if row.locked {
                        Text("Den setzt Swiftly selbst.")
                            .font(Theme.small)
                            .foregroundStyle(Theme.warning)
                    }
                }
            }

            Button {
                rows.append(HeaderRow())
            } label: {
                HStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                    Image(icon: "plus")
                        .accessibilityHidden(true)
                    Text("Header hinzufügen")
                }
            }
            .buttonStyle(.tv())
        }
    }
}

/// Edit the active server's custom headers, from Profile > Server.
struct TVOwnHeadersPage: View {
    let model: AppModel
    let close: () -> Void

    @State private var rows: [HeaderRow] = []
    @State private var secured: [OwnHeader] = []

    private var server: URL? { model.session?.serverURL }

    var body: some View {
        ZStack(alignment: .topLeading) {
            Theme.reason.ignoresSafeArea()
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    Text("Eigene Header")
                        .font(Theme.titleLarge)
                        .foregroundStyle(Theme.font)
                    TVAdvanced(rows: $rows, expanded: true)
                        .padding(.top, SwiftlyTokens.TV.Spacing.xl)
                    HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                        if rows.headers != secured {
                            Button("Sichern") {
                                guard let server else { return }
                                model.ownHeadersSafe(rows.headers, for: server)
                                secured = model.ownHeaders(for: server)
                                close()
                            }
                            .buttonStyle(.tv())
                        }
                        Button(rows.headers != secured ? "Abbrechen" : "Fertig", action: close)
                            .buttonStyle(.tv())
                    }
                    .padding(.top, SwiftlyTokens.TV.Spacing.xl)
                }
                .frame(width: 900, alignment: .leading)
                .frame(maxWidth: .infinity)
                .padding(.vertical, SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.lg)
            }
        }
        .onAppear {
            secured = model.ownHeaders(for: server)
            rows = HeaderRow.from(secured)
        }
    }
}
