import SwiftUI
import SwiftlyDesign

/// One answer of a `ConfirmSheet`.
struct ConfirmAnswer: Identifiable {
    let id = UUID()
    let symbol: String
    let text: String
    var cautionary = false
    let perform: () -> Void
}

/// **A question as the shared bottom sheet** (`SwiftlySheet`, mode `action`), instead of the system's
/// `.confirmationDialog`, which iOS 26+ draws as Liquid Glass. A title, an optional quiet note, one row per answer (a
/// cautionary one in the warning colour) and "Abbrechen". The sheet closes before an answer runs.
struct ConfirmSheet: View {
    @Binding var opened: Bool
    let title: String
    var note: String?
    let answers: [ConfirmAnswer]

    var body: some View {
        SwiftlySheet(opened: $opened, title: title,
                     actions: answers.map { SwiftlySheetAction(symbol: $0.symbol, title: Text(verbatim: $0.text),
                                                               cautionary: $0.cautionary, perform: $0.perform) },
                     note: note.map { LocalizedStringKey($0) })
    }
}
