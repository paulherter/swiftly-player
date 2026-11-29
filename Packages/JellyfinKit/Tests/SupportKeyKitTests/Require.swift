import Foundation

/// True under SWIFTLY_REQUIRE=1: a suite that is normally switched off by a missing environment (live server, fixture,
/// key file) then runs and fails instead, so a green gate means nothing was skipped.
let swiftlyRequire = ProcessInfo.processInfo.environment["SWIFTLY_REQUIRE"] == "1"
