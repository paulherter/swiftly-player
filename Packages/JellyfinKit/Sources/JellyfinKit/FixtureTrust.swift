// The switch SWIFTLY_FIXTURE_TRUST is given on the command line of one test build of the Mac app and nowhere else.
// `Werkzeuge/fixture-trust-guard.py` keeps it out of projects, schemes, scripts and finished packages.
#if SWIFTLY_FIXTURE_TRUST && !DEBUG
#error("SWIFTLY_FIXTURE_TRUST is for a Debug test build only: this app would accept a test certificate.")
#endif
#if SWIFTLY_FIXTURE_TRUST && !(targetEnvironment(macCatalyst) || os(macOS))
#error("SWIFTLY_FIXTURE_TRUST is for the Mac test app only (and the package tests on the Mac).")
#endif

#if DEBUG && SWIFTLY_FIXTURE_TRUST
import CryptoKit
import Foundation
import Security

/// **The Mac test app accepts one certificate, of the fixture server on this machine.** On the Mac a test certificate could only
/// be trusted by putting it into the keychain, which a test never does. So this one build knows it: exactly this certificate,
/// for exactly `127.0.0.1`, in the app with the test identity, in a run with `-SwiftlyLiveMemory`. Every other certificate and
/// every other name goes the system's way and is refused.
///
/// The same build keeps the fixture account over a new start (``accountsFile``, `SecretGate`), without the keychain.
///
/// Launch arguments: `-SwiftlyTestFixtureTrustOff` (the same app refuses the certificate: the counter-check),
/// `-SwiftlyTestFreshAccounts` (begins without the accounts of the last run).
public enum FixtureTrust {
    public static let bundle = "de.paulherter.swiftly.apple11ref"
    public static let host = "127.0.0.1"
    /// SHA-256 of the certificate itself (DER). `fixture-trust-guard.py --certificate <pem>` compares it with the file.
    public static let certificate = "262e0960e0839eacdc5a68e9717cd241d73bb95b914bc57996b58958a153ce9f"

    /// In the log at the launch, so it is in every binary built with the switch. The second name is one `store-guard.py` refuses
    /// in any package that is not straight out of a Debug folder.
    static let marker = "SwiftlyTestFixtureTrust SwiftlyTestWindowFrames"

    /// The app with the test identity, in a run that never opens the keychain.
    static let isTestApp = mayRun(bundle: Bundle.main.bundleIdentifier, arguments: ProcessInfo.processInfo.arguments)

    static func mayRun(bundle: String?, arguments: [String]) -> Bool {
        bundle == Self.bundle && arguments.contains("-SwiftlyLiveMemory")
    }

    private static let isOn = isTestApp && !ProcessInfo.processInfo.arguments.contains("-SwiftlyTestFixtureTrustOff")

    /// Whether the server of this challenge is the fixture server with the known certificate.
    public static func accepts(_ space: URLProtectionSpace) -> Bool {
        guard isOn, let trust = space.serverTrust else { return false }
        let leaf = (SecTrustCopyCertificateChain(trust) as? [SecCertificate])?.first
        return accepts(host: space.host, method: space.authenticationMethod, leaf: leaf.map { SecCertificateCopyData($0) as Data })
    }

    static func accepts(host: String, method: String, leaf: Data?) -> Bool {
        guard method == NSURLAuthenticationMethodServerTrust, host == Self.host, let leaf else { return false }
        return SHA256.hash(data: leaf).map { String(format: "%02x", $0) }.joined() == certificate
    }

    /// The answer of a session's delegate; whatever is not the known certificate is left to the system.
    public static func answer(_ challenge: URLAuthenticationChallenge,
                              _ completion: (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
        guard accepts(challenge.protectionSpace), let trust = challenge.protectionSpace.serverTrust else {
            completion(.performDefaultHandling, nil)
            return
        }
        completion(.useCredential, URLCredential(trust: trust))
    }

    /// Where the test app keeps its accounts: only inside its own container. `nil` keeps them in memory, as in every other build.
    public static let accountsFile: URL? = {
        guard isTestApp else { return nil }
        let home = URL(fileURLWithPath: NSHomeDirectory(), isDirectory: true)
        guard home.path.hasSuffix("/Library/Containers/\(bundle)/Data") else {
            NSLog("\(marker): no container, accounts stay in memory")
            return nil
        }
        let file = home.appendingPathComponent("Library/Application Support/fixture-trust-accounts.plist")
        if ProcessInfo.processInfo.arguments.contains("-SwiftlyTestFreshAccounts") { try? FileManager.default.removeItem(at: file) }
        return file
    }()

    /// Called once at the launch: says in the log what this build is.
    public static func announce() {
        NSLog("\(marker): test build, certificate \(isOn ? "accepted for \(host)" : "refused"), accounts in \(accountsFile == nil ? "memory" : "a file")")
    }
}

/// The app's sessions have no session delegate that answers for a certificate, so the system asks the delegate of the task.
extension OriginGuard {
    @objc(URLSession:task:didReceiveChallenge:completionHandler:)
    func urlSession(_ session: URLSession, task: URLSessionTask, didReceive challenge: URLAuthenticationChallenge,
                    completionHandler: @escaping @Sendable (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
        FixtureTrust.answer(challenge, completionHandler)
    }
}
#endif
