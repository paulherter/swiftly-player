#if DEBUG && SWIFTLY_FIXTURE_TRUST
import Foundation
import enum JellyfinKit.FixtureTrust

/// The Mac test app only: the core's requests accept the fixture server's certificate (`FixtureTrust` in `JellyfinKit`).
extension RedirectGuard {
    @objc(URLSession:task:didReceiveChallenge:completionHandler:)
    func urlSession(_ session: URLSession, task: URLSessionTask, didReceive challenge: URLAuthenticationChallenge,
                    completionHandler: @escaping @Sendable (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
        FixtureTrust.answer(challenge, completionHandler)
    }
}
#endif
