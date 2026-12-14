/// **A bounded memory that forgets the entry used longest ago** (least recently used).
///
/// Reading or writing an entry makes it the newest; when a write takes the count over `capacity`, the oldest entry goes.
/// Both are O(1) amortised: every use appends a stamped key to `order`, a stale stamp is skipped on eviction, and the
/// list is compacted when it outgrows four times the capacity.
struct RecentlyUsed<Key: Hashable, Value> {
    let capacity: Int
    private var entries: [Key: (value: Value, stamp: Int)] = [:]
    private var order: [(key: Key, stamp: Int)] = []
    private var head = 0
    private var clock = 0

    init(capacity: Int) {
        precondition(capacity > 0, "a memory needs room for one entry")
        self.capacity = capacity
    }

    var count: Int { entries.count }

    /// The entry under `key`, made the newest.
    mutating func value(for key: Key) -> Value? {
        guard let entry = entries[key] else { return nil }
        touch(key, entry.value)
        return entry.value
    }

    /// The entry under `key` without changing its age.
    func peek(_ key: Key) -> Value? { entries[key]?.value }

    /// Keeps `value` under `key` as the newest entry; forgets the oldest one when the memory is full.
    mutating func set(_ value: Value, for key: Key) {
        touch(key, value)
        while entries.count > capacity { evictOldest() }
    }

    private mutating func touch(_ key: Key, _ value: Value) {
        clock += 1
        entries[key] = (value, clock)
        order.append((key, clock))
        if order.count - head > capacity * 4 { compact() }
    }

    private mutating func evictOldest() {
        while head < order.count {
            let (key, stamp) = order[head]
            head += 1
            if entries[key]?.stamp == stamp {
                entries[key] = nil
                return
            }
        }
    }

    private mutating func compact() {
        order = order[head...].filter { entries[$0.key]?.stamp == $0.stamp }
        head = 0
    }
}
