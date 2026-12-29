import SwiftlyDesign
import SwiftUI

/// **iPad: "Anfragen" in the sidebar** (only while Seerr is connected). Search stays search in the top bar; this place holds
/// what the phone's empty Search tab shows from Seerr (the discover rails) and the person's own requests below, built
/// from the same parts.
struct SeerrRequestsPlace: View {
    let model: AppModel
    var active: Bool = true
    @State private var discover: SeerrSearchFlow

    init(model: AppModel, active: Bool = true) {
        self.model = model
        self.active = active
        _discover = State(initialValue: SeerrSearchFlow(model: model))
    }

    var body: some View {
        // No big title: the top
        // row's search stands right over the content, as on Start.
        // The glow like every root page: the first picture of the discover rows, else the start page's (the page had none).
        TabPage(Text(Region.requests.name), model: model, titleless: true,
                glowImage: discover.rails?.rails.first?.tiles.first?.poster.flatMap { URL(string: $0) } ?? StartGlow.image) {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: Theme.railsSpacing) {
                    SeerrDiscoverView(model: model, flow: discover)
                    // It brings the page margin itself, as in Verwaltung; a second one here set it 56 in under rails at 28 (F-113).
                    RequestsView(model: model, embedded: true)
                }
            }
        }
        .task(id: "\(active)-\(model.seerr.address ?? "")") {
            if active { await discover.loadDiscover() }
        }
    }
}
