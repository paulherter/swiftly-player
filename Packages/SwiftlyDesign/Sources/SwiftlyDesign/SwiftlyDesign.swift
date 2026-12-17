import CoreText
import Foundation

public enum SwiftlyDesign {
    private static let registration = Registration()

    /// Registers the bundled Onest variable font for this process. Safe to call more than once.
    /// Call it once at app start, before the first view is built.
    @discardableResult
    public static func registerFonts() -> Bool {
        registration.run()
    }

    static func fontURL() -> URL? {
        Bundle.module.url(forResource: "Onest-Variable", withExtension: "ttf", subdirectory: "Fonts")
    }

    private final class Registration: @unchecked Sendable {
        private let lock = NSLock()
        private var done: Bool?

        func run() -> Bool {
            lock.lock(); defer { lock.unlock() }
            if let done { return done }
            guard let url = SwiftlyDesign.fontURL() else { done = false; return false }
            var error: Unmanaged<CFError>?
            let ok = CTFontManagerRegisterFontsForURL(url as CFURL, .process, &error)
            // "Already registered" counts as success.
            let result = ok || (error?.takeRetainedValue()).map { CFErrorGetCode($0) == CTFontManagerError.alreadyRegistered.rawValue } == true
            done = result
            return result
        }
    }
}
