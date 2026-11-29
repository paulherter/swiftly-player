import Testing

@testable import SwiftlyCore

/// Signs in and waits until the core has the transfer layer's answer of the sign-in (it comes from a worker, and until
/// it is in the machine starts nothing). Waits on the core's own signal, no sleeping and no polling.
@MainActor
func signInAndWait(_ model: DownloadsModel, _ vm: DownloadsVm, account: String = "u1", client: Bool = true) async throws {
    try model.send(.signIn(account: account, client: client))
    _ = try await vm.transfersAnswered(seen: 0)
}
