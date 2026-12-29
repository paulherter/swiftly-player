#if DEBUG && SWIFTLY_FIXTURE_TRUST
import Foundation
import JellyfinKit
import SwiftlyAether

/// The Mac test app only: the player engine asks the same question as the app's own requests (`FixtureTrust`).
enum FixtureTrustLaunch {
    static func apply() {
        FixtureTrust.announce()
        EngineTLS.serverTrustEvaluator = { FixtureTrust.accepts($0) }
    }
}
#endif
