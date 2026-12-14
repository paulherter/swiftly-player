import Foundation

/// **A page's data owner, made once per page identity, on the page's first read.**
///
/// `@State` keeps only its first value, but `State(initialValue: Core(...))` in a view's `init` still builds a new
/// core (a Rust view model) on every re-init of the view, i.e. on every body pass of the parent; in a deep stack every
/// page below re-inits too. Hold the core here instead (`@State private var cores = PageCore<SeriesCore>()`) and read
/// it through `cores { SeriesCore(...) }`: the holder is cheap to throw away, the core is made exactly once.
/// Checked by `Werkzeuge/lint-page-core.py`.
@MainActor
final class PageCore<Core: AnyObject> {
    private var made = false
    private var core: Core?

    init() {}

    /// The core; `make` runs on the first read only (also when it returns `nil`: no account stays no account).
    func callAsFunction(_ make: () -> Core?) -> Core? {
        if !made {
            made = true
            core = make()
        }
        return core
    }

    private var triedFor: AnyHashable?

    /// The core, also made later: while it is `nil` (no account when the page opened), `make` runs again once `account`
    /// differs from the last try. Pass `model.session?.storageAccount`; reading it in `body` re-runs the page on sign-in.
    func callAsFunction(account: AnyHashable?, _ make: () -> Core?) -> Core? {
        if !made || (core == nil && account != triedFor) {
            made = true
            triedFor = account
            core = make()
        }
        return core
    }
}
