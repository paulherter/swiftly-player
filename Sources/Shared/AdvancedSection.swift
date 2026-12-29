import JellyfinKit
import SwiftUI
import SwiftlyDesign

/// **"Advanced": custom headers for a service in front of the server.**
///
/// Cloudflare Access, Authelia, Authentik, Pangolin: whoever secures
/// Jellyfin or Seerr this way lets the app through only with certain
/// headers (issue #4). Everyone else never needs this, so it is
/// **collapsed and empty**, and for whoever does not open it nothing
/// changes.
///
/// The values are credentials and are treated like a password: entered
/// obscured (`secret`), stored in the keychain, never logged.
///
/// On iPhone and iPad. Mac and TV have their own version with their own
/// fields (`MacAdvanced`, `TVAdvanced`), the same row below:
/// ``Kopfzeile``.
struct AdvancedSection: View {
    @Binding var rows: [HeaderRow]
    /// On its own page in settings there is nothing to expand.
    var expanded = false
    /// The intro from the core (`LoginFlowState.headersIntro`); when set it replaces the built-in text.
    var intro: String?

    @State private var opened = false

    var body: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
            if !expanded {
                HStack(spacing: 0) {
                Spacer(minLength: 0)
                Button {
                    // The design opens with one empty Name / Wert row, so the first tap already shows where to type.
                    withAnimation(Theme.reveal) { opened.toggle(); if opened, rows.isEmpty { rows.append(HeaderRow()) } }
                } label: {
                    HStack(spacing: SwiftlyTokens.Spacing.xs) {
                        Text("Erweitert")
                        Image(icon: "chevron.right", size: 11)
                            .font(.app(size: SwiftlyTokens.TypeScale.labelIndex.size, weight: .semibold))
                            .rotationEffect(.degrees(opened ? 90 : 0))
                            .accessibilityHidden(true)
                    }
                    .font(Theme.small)
                    .foregroundStyle(Theme.fontQuiet)
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressButton())
                .accessibilityHint(opened ? Text("Zuklappen") : Text("Aufklappen"))
                Spacer(minLength: 0)
                }
            }

            if opened || expanded { content }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        // Whoever has already entered headers should see them.
        .onAppear { if !rows.isEmpty { opened = true } }
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
            // The sign-in page (not expanded) carries the wording of design LG-17.
            Text(intro ?? (expanded
                 ? "Für einen Dienst vor deinem Server, etwa Cloudflare Access, Authelia oder Pangolin. Swiftly schickt die Header nur an diese Adresse."
                 : "Nur nötig, wenn vor deinem Server noch ein Dienst sitzt, etwa Cloudflare Access, Authelia oder Pangolin. Swiftly schickt die Header nur an diese Adresse."))
                .font(Theme.small)
                .foregroundStyle(Theme.fontVeryQuiet)
                .fixedSize(horizontal: false, vertical: true)

            ForEach($rows) { $row in
                VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
                    // Name and value side by side, an x at the end (design LG-17).
                    HStack(spacing: SwiftlyTokens.Spacing.sm) {
                        SwiftlyField.app(text: $row.name, symbol: "", placeholder: "Name")
                            .accessibilityLabel(Text("Header-Name"))
                        SwiftlyField.app(text: $row.value, symbol: "", placeholder: "Wert",
                                         secret: true, reveal: false)
                            .accessibilityLabel(Text("Header-Wert"))
                        Button {
                            withAnimation(Theme.reveal) { rows.removeAll { $0.id == row.id } }
                        } label: {
                            Image(icon: "xmark", size: 18)
                                .font(.app(size: SwiftlyTokens.TypeScale.labelAccount.size))
                                .foregroundStyle(Theme.fontVeryQuiet)
                                .frame(width: 44, height: 44)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(Theme.PressButton())
                        .accessibilityLabel(Text("Header entfernen"))
                    }
                    if row.locked {
                        Text("Den setzt Swiftly selbst.")
                            .font(Theme.small)
                            .foregroundStyle(Theme.warning)
                    }
                }
                .padding(.top, SwiftlyTokens.Spacing.xs)
            }

            Button {
                withAnimation(Theme.reveal) { rows.append(HeaderRow()) }
            } label: {
                HStack(spacing: SwiftlyTokens.Spacing.sm) {
                    Image(icon: "plus")
                        .accessibilityHidden(true)
                    Text("Header hinzufügen")
                }
            }
            .buttonStyle(.secondary())
            .padding(.top, SwiftlyTokens.Spacing.xs)
        }
    }
}

/// **The custom headers of the server the app is currently attached to.**
///
/// Editing after sign-in: from Settings, Server. Saving applies
/// immediately to every further request, including images and downloads.
struct OwnHeadersPage: View {
    let model: AppModel

    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    /// In the Mac's settings the page is as wide as the other areas.
    @Environment(\.settingsWindow) private var settingsWindow
    @State private var rows: [HeaderRow] = []
    @State private var secured: [OwnHeader] = []

    private var server: URL? { model.session?.serverURL }

    var body: some View {
        ZStack(alignment: .top) {
            PageGround()
            VStack(spacing: 0) {
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        AdvancedSection(rows: $rows, expanded: true)
                            .padding(.top, SwiftlyTokens.Spacing.sm)
                        if rows.headers != secured {
                            Button("Sichern") {
                                guard let server else { return }
                                model.ownHeadersSafe(rows.headers, for: server)
                                secured = model.ownHeaders(for: server)
                            }
                            .buttonStyle(.primary())
                            .padding(.top, SwiftlyTokens.Spacing.xl)
                        }
                    }
                    .padding(.horizontal, Theme.margin(wide: wide))
                    .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
                    .frame(maxWidth: !settingsWindow ? Theme.formWidth : .infinity, alignment: .leading)
                    .frame(maxWidth: .infinity, alignment: wide ? .center : .leading)
                }
                .scrollIndicators(.hidden)
                .scrollDismissesKeyboard(.interactively)
            }
            .fadingUnderSubpageHeader(title: String(localized: "Eigene Header")) { back() }
        }
        #if os(iOS)
        .toolbar(.hidden, for: .navigationBar)
        .background(SwipeBack())
        #endif
        .onAppear {
            secured = model.ownHeaders(for: server)
            rows = HeaderRow.from(secured)
        }
    }
}
