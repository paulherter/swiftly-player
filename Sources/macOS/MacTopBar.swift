import JellyfinKit
import SwiftlyCore
import SwiftlyDesign
import SwiftUI

/// The search term of the Mac's top-bar field while the Search section is open. The field stands in the window's top row
/// (the iPad's `PadTopSearch`), the results in the page below; this is what both read.
@MainActor @Observable final class MacSearchBox {
    static let shared = MacSearchBox()
    var term = ""
    /// Raised by ⌘F and by opening the section: the field takes the focus.
    var focusTick = 0
    /// Raised by Return in the field: the page stores the term in "Zuletzt gesucht".
    var submits = 0
}

/// **Anfragen** (iPad: `SeerrRequestsPlace`): Seerr's discover rails and the person's own requests, a sidebar section
/// while Seerr is connected. No big title.
struct MacRequestsPlace: View {
    let model: AppModel
    @State private var discover: SeerrSearchFlow

    init(model: AppModel) {
        self.model = model
        _discover = State(initialValue: SeerrSearchFlow(model: model))
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Theme.railsSpacing) {
                MacSeerrRails(model: model, flow: discover)
                MacRequestsContent(model: model)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Theme.edgeSpacing)
            .padding(.top, Theme.rootContentTop)
            .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
        }
        .scrollIndicators(.never)
        .pagesScroll()
        .task(id: model.seerr.connected) { await discover.loadDiscover() }
    }
}
