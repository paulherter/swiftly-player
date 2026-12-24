import SwiftUI
#if os(tvOS)
import SwiftlyDesign
#endif

/// The core's `InsecureServer` question (https did not answer, the server is not on the local network): the texts
/// come from the core's catalog; the shell only shows them and forwards the answer (`insecure_answer`).
struct InsecureAsk: Error, Equatable, Decodable, Sendable {
    let unsicher: Bool
    /// The http address the question is about.
    let adresse: String
    let host: String
    let frage: String
    let detail: String
    let erlauben: String
    let ablehnen: String
    /// The sentence shown on the address step after "Abbrechen".
    let fehler: String

    /// The question inside a `linkUp` answer, `nil` for a normal answer.
    static func read(_ text: String) -> InsecureAsk? {
        guard text.contains("\"unsicher\"") else { return nil }
        return try? JSONDecoder().decode(InsecureAsk.self, from: Data(text.utf8))
    }
}

extension View {
    /// The native alert of the question: "Abbrechen" is the safe choice, "Trotzdem verbinden" the other.
    func insecureServerAlert(_ ask: InsecureAsk?, answer: @escaping (Bool) -> Void) -> some View {
        #if os(tvOS)
        swiftlyDialogHost { $0.insecureAlert(ask, answer: answer) }
        #else
        insecureAlert(ask, answer: answer)
        #endif
    }

    private func insecureAlert(_ ask: InsecureAsk?, answer: @escaping (Bool) -> Void) -> some View {
        alert(
            ask?.frage ?? "",
            isPresented: Binding(get: { ask != nil }, set: { if !$0, ask != nil { answer(false) } }),
            presenting: ask,
            actions: { ask in
                Button(ask.ablehnen, role: .cancel) { answer(false) }
                Button(ask.erlauben) { answer(true) }
            },
            message: { ask in Text(ask.detail) })
    }
}
