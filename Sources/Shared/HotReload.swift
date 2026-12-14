import SwiftUI

/// **Hot reload hook (Debug builds only).** Put `@HotReload private var hotReload` into a view and its `body` is evaluated
/// again each time InjectionLite has loaded changed code into the running app (it posts `INJECTION_BUNDLE_NOTIFICATION`).
/// Without it an injected `body` only shows after the next state change. In Release the wrapper is an empty value that
/// observes nothing; InjectionLite itself is compiled to nothing there (`#if DEBUG` in the package).
#if DEBUG && !SWIFTLY_HOT
/// **Hot reload is off unless the build asks for it** (`SWIFTLY_HOT_FLAG=SWIFTLY_HOT` on the xcodebuild line). InjectionLite starts in
/// `+load` of every Debug app and watches the source files in the whole home folder, so an edit or a branch switch in one tree
/// injected changed code into the running test app of another chat: a new field in `TabPage` and the running app crashed in
/// `TabPage.body` (`eval3.dylib`, F6 of 11.12.), and proof pictures could show code that was not the build. InjectionLite does not
/// start when a class named `InjectionNext` exists; this is that class.
@objc(InjectionNext) final class HotReloadOff: NSObject {}
#endif

#if DEBUG
@MainActor
final class HotReloadSignal: ObservableObject {
    static let shared = HotReloadSignal()
    @Published private(set) var generation = 0
    private init() {
        NotificationCenter.default.addObserver(forName: Notification.Name("INJECTION_BUNDLE_NOTIFICATION"),
                                               object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.generation += 1 }
        }
    }
}

@MainActor @propertyWrapper
struct HotReload: DynamicProperty {
    @ObservedObject private var signal = HotReloadSignal.shared
    var wrappedValue: Int { signal.generation }
}
#else
@propertyWrapper
struct HotReload {
    var wrappedValue: Int { 0 }
}
#endif
