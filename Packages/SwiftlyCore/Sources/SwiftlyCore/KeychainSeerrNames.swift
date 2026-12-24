import Foundation
import Security

/// The names Seerr keeps something under in the Keychain, for `AccountsModel.clearStraySeerrPasswords`: the core decides
/// which passwords go. Only this app's own service is listed, no value is read, and nothing is logged.
public final class KeychainSeerrNames: SeerrPasswordNames {
    private let secrets: KeychainSecretStore
    private let gate: SecretGate

    public convenience init(service: String = ProofIsolation.keychainService()) {
        self.init(service: service, dataProtection: true, gate: .shared)
    }

    init(service: String, dataProtection: Bool, gate: SecretGate) {
        secrets = KeychainSecretStore(service: service, dataProtection: dataProtection, gate: gate)
        self.gate = gate
    }

    public func names() -> [String]? {
        var query = secrets.query("")
        query[kSecAttrAccount as String] = nil
        return gate.names(query)?.filter { $0.hasPrefix("seerr|") }
    }

    public func remove(name: String) -> Bool {
        do { try secrets.remove(name: name) } catch { return false }
        return true
    }
}
