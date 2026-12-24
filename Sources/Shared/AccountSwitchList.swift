import JellyfinKit
import SwiftlyDesign
import SwiftUI

// MARK: - One list of accounts, two places

// The list of profiles is the same as the list in the pop-up.
// The Konto page and the "Konto wechseln" pop-up both draw `AccountSwitchList`: same pictures, same order
// (`model.accounts`), same server line. Nothing about an account is decided anywhere else.

/// What the list says about each account, in one place.
enum AccountSwitchPeople {
    /// Picture, name, and the server line "Swiftly Engine · Servername" (host while the name is unknown).
    @MainActor static func people(_ model: AppModel) -> [SwiftlySwitcherPerson] {
        model.accounts.map { account in
            SwiftlySwitcherPerson(id: account.accountKey, name: account.userName,
                                  under: line(model.serverLabel(for: account), account.serverKindShownName),
                                  image: model.userImageURL(for: account),
                                  picture: model.storedUserImage(for: account),
                                  active: account.accountKey == model.session?.accountKey)
        }
    }

    /// The kind first: a long server name ends in "…", the kind is never the part that is cut.
    static func line(_ server: String, _ kind: String) -> String { "\(kind) · \(server)" }
}

struct AccountSwitchList: View {
    let model: AppModel
    /// Runs after a tap (the pop-up closes itself).
    var picked: () -> Void = {}

    var body: some View {
        SwiftlySwitcher(.list, people: AccountSwitchPeople.people(model),
                        checkGlyph: Image(icon: "checkmark", size: 16), accent: Theme.accent, line: Theme.line,
                        pick: { key in
            if key != model.session?.accountKey {
                Theme.jerk(.medium)
                model.switchAccount(toward: key)
            }
            picked()
        })
        .appParts()
    }
}

/// The "Konto wechseln" pop-up: the same list in the family's sheet.
struct AccountSwitchSheet: View {
    let model: AppModel
    @Binding var opened: Bool
    @State private var contentHeight: CGFloat = 0

    var body: some View {
        SwiftlySheet(opened: $opened) {
            SwiftlySheetTitle(text: Text("Konto wechseln"))
            ScrollView {
                AccountSwitchList(model: model, picked: { opened = false })
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { contentHeight = $0 }
            }
            .frame(height: min(contentHeight, SwiftlyPartsTheme.sheetListMax))
            .scrollIndicators(.hidden)
            .swiftlySheetListFade()
            SwiftlySheetEnd { opened = false }
        }
    }
}

extension AppModel {
    /// The server a person belongs to, for the second line of the account list: the connected server by its name
    /// (and version is not needed there), every other by its address.
    func serverLabel(for account: Session) -> String {
        let host = account.serverURL.host() ?? account.serverURL.absoluteString
        if account.serverURL.host() == sessionServer?.host(), let serverName, !serverName.isEmpty { return serverName }
        return host
    }
}
