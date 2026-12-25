import Foundation
import Security
import UIKit

/// The platform pieces of the real app that Rust calls through the C table: HTTP over `URLSession` (the same
/// configuration and redirect rule as `Packages/SwiftlyCore/.../URLSessionHttpClient.swift`, so system trust, user CAs,
/// proxy and the local network prompt behave as in the real app) and the Keychain under this app's own service.
enum HostPlatform {
    /// Whether the real app runs (registered at launch); false with `--demo`.
    nonisolated(unsafe) static var isLive = false

    static let service = "de.paulherter.swiftly.rustui.secrets"

    nonisolated(unsafe) private static var table = SwiftlyPlatform(
        ctx: nil, http: httpCall, secret_get: secretGet, secret_set: secretSet, secret_remove: secretRemove, release: releaseBuffer)

    /// Registers everything with the Rust core. Call once, before the first `RustView` lays out.
    static func register() {
        let fm = FileManager.default
        let support = fm.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("Swiftly", isDirectory: true)
        let caches = fm.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("Swiftly", isDirectory: true)
        try? fm.createDirectory(at: support, withIntermediateDirectories: true)
        try? fm.createDirectory(at: caches, withIntermediateDirectories: true)
        isLive = true
        swiftly_rust_init_live(&table, support.path, caches.path, UIDevice.current.name)
    }

    // MARK: HTTP

    /// 15 s / 20 s, waits for connectivity (local network permission), no cache: as `URLSessionHttpClient`.
    static let session: URLSession = {
        let c = URLSessionConfiguration.default
        c.waitsForConnectivity = true
        c.timeoutIntervalForRequest = 15
        c.timeoutIntervalForResource = 20
        c.urlCache = nil
        c.requestCachePolicy = .reloadIgnoringLocalCacheData
        return URLSession(configuration: c, delegate: RedirectGuard(), delegateQueue: nil)
    }()

    private static let httpCall: @convention(c) (UnsafeMutableRawPointer?, UnsafePointer<CChar>?, UnsafePointer<CChar>?, UnsafePointer<CChar>?, UnsafePointer<UInt8>?, Int, Int32, Int32, UnsafeMutablePointer<Int>?) -> UnsafeMutablePointer<UInt8>? = { _, method, url, headers, body, bodyLen, timeoutMs, redirects, outLen in
        #if DEBUG
        dispatchPrecondition(condition: .notOnQueue(.main))  // blocks on a semaphore: never on the main thread
        #endif
        guard let method, let url, let u = URL(string: String(cString: url)) else { return nil }
        var request = URLRequest(url: u)
        request.httpMethod = String(cString: method)
        if let headers {
            for line in String(cString: headers).split(separator: "\n") {
                guard let sep = line.range(of: ": ") else { continue }
                request.setValue(String(line[sep.upperBound...]), forHTTPHeaderField: String(line[..<sep.lowerBound]))
            }
        }
        if let body, bodyLen > 0 { request.httpBody = Data(bytes: body, count: bodyLen) }
        if timeoutMs > 0 { request.timeoutInterval = Double(timeoutMs) / 1000 }
        let wait = DispatchSemaphore(value: 0)
        nonisolated(unsafe) var answer = Data()
        let task = session.dataTask(with: request) { data, response, error in
            answer = encode(data: data, response: response, error: error, fallback: u)
            wait.signal()
        }
        // The rule of the core travels with the task: one session serves every request.
        task.taskDescription = RedirectRule(rawValue: redirects)?.name ?? RedirectRule.refuse.name
        task.resume()
        wait.wait()
        guard let out = malloc(answer.count)?.assumingMemoryBound(to: UInt8.self) else { return nil }
        answer.copyBytes(to: out, count: answer.count)
        outLen?.pointee = answer.count
        return out
    }

    private static func encode(data: Data?, response: URLResponse?, error: Error?, fallback: URL) -> Data {
        if let error {
            let ns = error as NSError
            guard ns.domain == NSURLErrorDomain else { return Data("Enet:-1005\n\(ns.domain) \(ns.code)".utf8) }
            if ns.code == NSURLErrorCancelled { return Data("Ecancelled\n".utf8) }
            if (-1206 ... -1200).contains(ns.code) { return Data("Ecert\n\(ns.localizedDescription)".utf8) }
            return Data("Enet:\(ns.code)\n\(ns.localizedDescription)".utf8)
        }
        guard let http = response as? HTTPURLResponse else { return Data("Enet:-1005\nno HTTP response".utf8) }
        var out = Data("S\(http.statusCode)\n".utf8)
        for (k, v) in http.allHeaderFields {
            if let k = k as? String, let v = v as? String { out.append(Data("\(k): \(v.replacingOccurrences(of: "\n", with: " "))\n".utf8)) }
        }
        out.append(Data("x-final-url: \((http.url ?? fallback).absoluteString)\n\n".utf8))
        out.append(data ?? Data())
        return out
    }

    // MARK: Keychain (own service; the default access group of this app id, never the real app's items)

    private static func query(_ name: String) -> [String: Any] {
        [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service, kSecAttrAccount as String: name]
    }

    private static let secretGet: @convention(c) (UnsafeMutableRawPointer?, UnsafePointer<CChar>?) -> UnsafeMutablePointer<CChar>? = { _, name in
        guard let name else { return nil }
        var q = query(String(cString: name))
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var out: CFTypeRef?
        guard SecItemCopyMatching(q as CFDictionary, &out) == errSecSuccess, let data = out as? Data,
              let text = String(data: data, encoding: .utf8) else { return nil }
        return strdup(text)
    }

    private static let secretSet: @convention(c) (UnsafeMutableRawPointer?, UnsafePointer<CChar>?, UnsafePointer<CChar>?) -> Void = { _, name, value in
        guard let name, let value else { return }
        let q = query(String(cString: name))
        SecItemDelete(q as CFDictionary)
        var add = q
        add[kSecValueData as String] = Data(String(cString: value).utf8)
        add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        SecItemAdd(add as CFDictionary, nil)
    }

    private static let secretRemove: @convention(c) (UnsafeMutableRawPointer?, UnsafePointer<CChar>?) -> Void = { _, name in
        guard let name else { return }
        SecItemDelete(query(String(cString: name)) as CFDictionary)
    }

    private static let releaseBuffer: @convention(c) (UnsafeMutableRawPointer?, UnsafeMutableRawPointer?) -> Void = { _, ptr in free(ptr) }
}

/// What the core lets a request do with a redirect (`redirect_rule` in `platform.rs`). A redirect that is not followed
/// comes back as the answer.
enum RedirectRule: Int32 {
    case follow = 0
    case keepMethod = 1
    case refuse = 2

    var name: String { "redirects:\(rawValue)" }

    /// Whether a request sent as `original` may go on as `redirected`; a missing method counts as GET.
    static func allows(_ description: String?, original: String?, redirected: String?) -> Bool {
        switch description {
        case RedirectRule.follow.name: true
        case RedirectRule.keepMethod.name: (original ?? "GET").uppercased() == (redirected ?? "GET").uppercased()
        default: false
        }
    }
}

/// As `RedirectGuard` of the real app: a redirect to another server keeps only Accept, User-Agent, Range and (with a body)
/// Content-Type, and an address made for it (`AddressAccess`).
final class RedirectGuard: NSObject, URLSessionTaskDelegate {
    func urlSession(
        _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest
    ) async -> URLRequest? {
        guard RedirectRule.allows(task.taskDescription, original: task.originalRequest?.httpMethod, redirected: request.httpMethod)
        else { return nil }
        // Content is for the server it was sent to: where the method stays (307, 308) the 3xx answer is the result.
        let sent = task.originalRequest
        if let from = response.url ?? sent?.url, let to = request.url, !Self.sameServer(from, to),
           sent?.httpBody != nil || sent?.httpBodyStream != nil,
           RedirectRule.allows(RedirectRule.keepMethod.name, original: sent?.httpMethod, redirected: request.httpMethod) { return nil }
        return Self.next(request, after: response, of: task)
    }

    /// Judged step by step, from the address that answered: what another server did not get is gone for the rest of the way,
    /// also when it leads back. The own server keeps everything; `Authorization` the system takes out at every step.
    static func next(_ request: URLRequest, after response: HTTPURLResponse, of task: URLSessionTask) -> URLRequest {
        let sent = task.currentRequest ?? task.originalRequest
        var next = request
        let hasBody = next.httpBody != nil || next.httpBodyStream != nil
        if let from = response.url ?? sent?.url, let to = next.url, !sameServer(from, to) {
            // Without the range the other server would send the whole file.
            let kept = ["accept", "user-agent", "range"] + (hasBody ? ["content-type"] : [])
            // One by one: setting `allHTTPHeaderFields` only adds, what is missing in it stays.
            for name in (next.allHTTPHeaderFields ?? [:]).keys where !kept.contains(name.lowercased()) {
                next.setValue(nil, forHTTPHeaderField: name)
            }
            next.url = AddressAccess.without(to, sentBy: task.originalRequest)
        } else {
            if next.value(forHTTPHeaderField: "Authorization") == nil {
                next.setValue(sent?.value(forHTTPHeaderField: "Authorization"), forHTTPHeaderField: "Authorization")
            }
            if !hasBody { next.setValue(nil, forHTTPHeaderField: "Content-Type") }
        }
        return next
    }

    /// The same name on the same port, or the same name moving from http to https on any port; never from https to http.
    /// Nothing goes out over https before the system has accepted the certificate.
    static func sameServer(_ from: URL, _ to: URL) -> Bool {
        func secure(_ url: URL) -> Bool { url.scheme?.lowercased() == "https" }
        func port(_ url: URL) -> Int { url.port ?? (secure(url) ? 443 : 80) }
        guard from.host?.lowercased() == to.host?.lowercased() else { return false }
        return secure(from) == secure(to) ? port(from) == port(to) : secure(to)
    }
}
