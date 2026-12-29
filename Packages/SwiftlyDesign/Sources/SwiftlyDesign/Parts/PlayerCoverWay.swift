/// **How the big player's cover comes and goes, settled when it opens.** Someone can switch "Bewegung reduzieren" while the player
/// stands: the way out then stays the one of the way in, or the cover would leave with nobody knowing.
struct PlayerCoverWay<Item: Identifiable> {
    /// The cover standing now fades (`true`) or moves (`false`); `nil` while none stands.
    private(set) var fades: Bool?
    /// What fades in, stands or fades out; the caller's item is gone before a fade out ends.
    private(set) var fading: Item?

    /// The caller set another item, or took it away.
    mutating func asked(for item: Item?, reduced: Bool) {
        guard let item else { return }   // on its way out: it leaves the way it came
        fades = reduced
        fading = reduced ? item : nil
    }

    /// The fade out of `id` is over. A player opened again meanwhile stays.
    mutating func faded(_ id: Item.ID) { if fading?.id == id { fading = nil } }

    /// The system took the cover away.
    mutating func taken() { fading = nil }

    /// Nothing stands any more: the next one is settled anew.
    mutating func gone() {
        fades = nil
        fading = nil
    }

    /// The way of the cover, before it is settled the one that would be taken.
    func isFade(reduced: Bool) -> Bool { fades ?? reduced }

    /// What the presentation stands on.
    func shown(_ item: Item?, reduced: Bool) -> Item? { isFade(reduced: reduced) ? fading : item }
}
