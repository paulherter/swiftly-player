import Foundation
import JellyfinKit
import SwiftlyCore

/// Where a server answers under now, as the core's address check reports it (`ServerMoveInfo`, `moved` in its JSON answers).
struct ServerMoved: Decodable, Equatable, Sendable {
    /// The address that was asked, and the one that answered.
    let from: String
    let to: String
    /// Another name: the user has not agreed to it yet, so nothing goes on there.
    let ask: Bool
    /// Still the own server: the user's own headers go along. Otherwise they stay behind, also under the same name.
    let ownHeaders: Bool
}

/// The user's own headers around one address check: the ones just typed are down for every address the check may ask while it
/// runs, afterwards only where they belong. One rule for every page that checks an address.
struct CheckHeaders {
    private let typed: [JellyfinKit.OwnHeader]
    private let asked: [URL]
    private let before: [[JellyfinKit.OwnHeader]]

    /// - Parameter headers: from "Erweitert"; empty for almost everyone, then the table stays as it is.
    init(_ headers: [JellyfinKit.OwnHeader], for asked: [URL]) {
        typed = OwnHeaders.cleaned(headers)
        self.asked = asked
        before = asked.map { OwnHeaders.registered(for: $0) }
        guard !typed.isEmpty else { return }
        for address in asked { OwnHeaders.setDown(typed, for: address) }
    }

    /// The table as it was before the check.
    func undo() {
        guard !typed.isEmpty else { return }
        for (address, old) in zip(asked, before) { OwnHeaders.setDown(old, for: address) }
    }

    /// The server answers at `address`: what to store for it, `nil` when there is nothing to store. The typed headers are gone
    /// from every other address. Headers saved for the old address go along to a new one of the own server that has none.
    func settled(at address: URL, moved: ServerMoved?) -> [JellyfinKit.OwnHeader]? {
        undo()
        if let moved, moved.ask || !moved.ownHeaders { return nil }
        if !typed.isEmpty { return typed }
        guard let old = moved.flatMap({ URL(string: $0.from) }), OwnHeaders.registered(for: address).isEmpty else { return nil }
        let saved = OwnHeaders.registered(for: old)
        return saved.isEmpty ? nil : saved
    }

    /// What a sign-in after this check says about it: the core then keeps a known account at the address it had.
    func signInFrom(_ moved: ServerMoved?) -> SwiftlyCore.SignInFrom? {
        moved.map { SwiftlyCore.SignInFrom(asked: $0.from, typed: typed.map { SwiftlyCore.OwnHeader(name: $0.name, value: $0.value) }) }
    }
}

extension SwiftlyCore.SignedIn {
    /// The address the account is saved under. Everything this device keeps for the account goes there: a server that has moved
    /// is asked at another address (`asked`) than the one a known account keeps.
    func savedAddress(asked: URL) -> URL { URL(string: account.baseUrl) ?? asked }

    /// The headers to store after the sign-in, each list with its address: typed ones where the account is saved. The check left
    /// them at the address it was led to; they go from there unless another account uses it (`accounts`: all addresses in use).
    func headersToStore(asked: URL, from: SwiftlyCore.SignInFrom?, accounts: [String]) -> [(headers: [JellyfinKit.OwnHeader], address: URL)] {
        let saved = savedAddress(asked: asked), there = Session.serverIdentity(of: asked)
        guard let from, Session.serverIdentity(of: saved) != there else { return [] }
        var all: [(headers: [JellyfinKit.OwnHeader], address: URL)] = []
        if !from.typed.isEmpty { all.append((from.typed.map { JellyfinKit.OwnHeader(name: $0.name, value: $0.value) }, saved)) }
        if !accounts.contains(where: { URL(string: $0).map { Session.serverIdentity(of: $0) } == there }) { all.append(([], asked)) }
        return all
    }
}
