import Foundation

/// Debug builds only: the launch argument `-SwiftlyTestPublicHosts host1,host2` (read through
/// UserDefaults, e.g. `xcrun simctl launch … -SwiftlyTestPublicHosts 127.0.0.1`) marks those hosts as
/// "public" for the core's http-fallback rule, so a fixture on a local address can show the
/// insecure-server prompt. The core only honours it in a debug build (`swiftly-net`); in Release this
/// file compiles to nothing.
enum TestPublicHosts {
    static func apply() {
        #if DEBUG
        guard let hosts = UserDefaults.standard.string(forKey: "SwiftlyTestPublicHosts"), !hosts.isEmpty else { return }
        setenv("SWIFTLY_TEST_PUBLIC_HOSTS", hosts, 1)
        #endif
    }
}
