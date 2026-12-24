import Foundation

/// **When the Live TV observe loops run.** Each surface that shows live data holds the gate under its own name
/// (repeat calls are harmless); the loops run only while someone holds it and the app is in the foreground.
struct LiveObserverGate: Equatable {
    private(set) var holders: Set<String> = []
    private(set) var foreground = true

    var shouldRun: Bool { foreground && !holders.isEmpty }

    /// Each mutator returns whether `shouldRun` flipped, so the caller starts or stops the loops only then.
    @discardableResult mutating func hold(_ owner: String) -> Bool { change { $0.holders.insert(owner) } }
    @discardableResult mutating func release(_ owner: String) -> Bool { change { $0.holders.remove(owner) } }
    @discardableResult mutating func setForeground(_ on: Bool) -> Bool { change { $0.foreground = on } }

    // MARK: The guide in the core

    /// The pages that show the guide. Its clock (the now line, the time left, the refresh) runs only while one of them is on
    /// screen. "Programm" pushed over the Live TV page is a second one: the page under it goes away after it came.
    private(set) var guidePages: Set<String> = []

    mutating func guideOpened(_ page: String) { guidePages.insert(page) }
    /// A page with the guide went away. Returns whether the core has to hear "not visible": not while another one shows it.
    mutating func guideClosed(_ page: String) -> Bool {
        guidePages.remove(page) != nil && guidePages.isEmpty
    }

    private mutating func change(_ edit: (inout Self) -> some Any) -> Bool {
        let before = shouldRun
        _ = edit(&self)
        return before != shouldRun
    }
}
