#if canImport(StoreKit) && canImport(Observation)
import Foundation
import JellyfinKit
import Observation
import StoreKit

/// The one holder of the hand-out's state. Not persisted.
@MainActor
@Observable
public final class SupportKeyModel {
    public static let shared = SupportKeyModel()

    public private(set) var state: SupportKeyState = .idle
    private var running = false

    private static let endpoint = URL(string: "https://pay.paulherter.de/apple-key")!

    /// Back to the quiet state (the page closes, the key goes with it).
    public func reset() {
        guard !running else { return }
        state = .idle
    }

    /// Asks for the key with the current plan's signed purchase record.
    public func fetch() {
        guard !running else { return }
        running = true
        state = .loading
        Task {
            let result = await Self.request()
            state = result
            running = false
        }
    }

    private static func request() async -> SupportKeyState {
        guard let jws = await currentRecord() else { return .failed(.noPurchase) }
        var request = URLRequest(url: endpoint, timeoutInterval: 20)
        request.httpMethod = "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try? JSONSerialization.data(withJSONObject: ["transaction": jws])
        do {
            let (data, response) = try await URLSession.shared.data(for: request)
            return SupportKeyReply.state(status: (response as? HTTPURLResponse)?.statusCode ?? 0, body: data)
        } catch {
            return .failed(.offline)
        }
    }

    /// The signed record (JWS) of the plan that is active now: lifetime first, else the
    /// newest monthly one. Sent as it is; the server checks it.
    private static func currentRecord() async -> String? {
        var best: (transaction: Transaction, jws: String)?
        for await entry in Transaction.currentEntitlements {
            guard case let .verified(transaction) = entry,
                  let plan = SupportProductID.plan(for: transaction.productID), plan != .tip,
                  transaction.revocationDate == nil else { continue }
            if best == nil || plan == .lifetime
                || transaction.purchaseDate > best!.transaction.purchaseDate {
                best = (transaction, entry.jwsRepresentation)
            }
        }
        return best?.jws
    }
}
#endif
