import Foundation

/// Debug proof hook: `-SwiftlyTestCorruptBundle <account>` (`konten`, `konten.emby` or `konten.plex`) overwrites that
/// account bundle in the Keychain with junk before the app reads it, so a proof run can show what the app does with a
/// bundle it cannot decode (u7-1). Example: `xcrun simctl launch <udid> <bundle id> -SwiftlyFixture <url> -SwiftlyTestCorruptBundle konten.emby`.
///
/// Only a DEBUG build honours it, and only in a proof run (`ProofIsolation`: it then writes the throwaway proof service,
/// never the real accounts). Everything is inside `#if DEBUG`, so a Release build has no trace of it; `Werkzeuge/apple-debug-hook-guard.py`
/// (family `SwiftlyTest*`) and `apple-tree-build.sh --release-check` prove that on the built binary.
public enum CorruptBundleHook {
    #if DEBUG
    /// What the hook writes: text that is no JSON.
    public static let junk = "setup-e garbage"
    static let accounts: Set<String> = ["konten", "konten.emby", "konten.plex"]

    /// Reads the process arguments; call once at launch, before anything reads accounts.
    public static func apply() {
        apply(arguments: ProcessInfo.processInfo.arguments, store: KeychainSecretStore(service: ProofIsolation.keychainService()))
    }

    /// The same with arguments and store given (for tests). Returns the account it corrupted.
    @discardableResult
    static func apply(arguments: [String], store: KeychainSecretStore, debugBuild: Bool = true) -> String? {
        guard debugBuild, ProofIsolation.isProofRun(arguments),
              let at = arguments.firstIndex(of: "-SwiftlyTestCorruptBundle"), arguments.indices.contains(at + 1),
              accounts.contains(arguments[at + 1]) else { return nil }
        let account = arguments[at + 1]
        return store.save(Data(junk.utf8), account) == errSecSuccess ? account : nil
    }
    #else
    /// A Release build has no hook: neither the argument name nor the junk text is compiled in.
    public static func apply() {}
    #endif
}
