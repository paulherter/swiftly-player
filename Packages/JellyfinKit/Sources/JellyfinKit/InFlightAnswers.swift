import Foundation

/// **One question per key at a time, one answer for every asker.** A second caller for a key that is being asked awaits
/// the running question instead of getting "no answer"; a missing answer (`nil`, e.g. offline) is not remembered.
@MainActor
public final class InFlightAnswers<Value: Sendable> {
    private var known: [String: Value] = [:]
    private var asking: [String: Task<Value?, Never>] = [:]

    public init() {}

    public func cached(_ key: String) -> Value? { known[key] }

    public func answer(_ key: String, ask: @escaping @MainActor () async -> Value?) async -> Value? {
        if let hit = known[key] { return hit }
        if let running = asking[key] { return await running.value }
        let task = Task { await ask() }
        asking[key] = task
        let result = await task.value
        asking[key] = nil
        if let result { known[key] = result }
        return result
    }

    public func forget() { known = [:] }
}

/// **A value that belongs to one account.** A result that arrives after the account changed is dropped, and a read for
/// another account sees nothing, so an old account's answer never shows under the new one.
public struct AccountScoped<Value: Sendable>: Sendable {
    public private(set) var key: String?
    public private(set) var value: Value?

    public init() {}

    /// The value, only for the account it was stored for.
    public func value(for account: String?) -> Value? { account != nil && account == key ? value : nil }

    /// Stores `value` for `account` unless the session has moved on to `current`; returns whether it was kept.
    @discardableResult
    public mutating func store(_ value: Value?, for account: String, current: String?) -> Bool {
        guard account == current else { return false }
        key = account
        self.value = value
        return true
    }

    /// Clears the value when the account is not the one it belongs to.
    public mutating func reset(ifNot account: String?) {
        if key != account { key = nil; value = nil }
    }
}
