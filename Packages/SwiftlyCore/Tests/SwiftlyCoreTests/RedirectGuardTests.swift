import Foundation
import Testing

@testable import SwiftlyCore

/// `KeepPostRedirects` of the old Seerr sign-in session, now the host side of `NetRequest.keepMethod`.
@Suite("Redirect guard")
struct RedirectGuardTests {
    @Test func aMissingMethodCountsAsGet() {
        #expect(RedirectGuard.keepsMethod(original: nil, redirected: "GET"))
        #expect(RedirectGuard.keepsMethod(original: "post", redirected: "POST"))
    }

    @Test func aPostTurnedIntoAGetIsNotKept() {
        #expect(!RedirectGuard.keepsMethod(original: "POST", redirected: "GET"))
        #expect(!RedirectGuard.keepsMethod(original: "POST", redirected: nil))
    }

    @Test func contentStaysOnHttps() {
        let secure = URL(string: "https://a.test/in"), plain = URL(string: "http://a.test/in")
        #expect(RedirectGuard.contentLeavesHttps(hasContent: true, from: secure, to: plain))
        #expect(!RedirectGuard.contentLeavesHttps(hasContent: false, from: secure, to: plain))
        #expect(!RedirectGuard.contentLeavesHttps(hasContent: true, from: secure, to: secure))
        #expect(!RedirectGuard.contentLeavesHttps(hasContent: true, from: plain, to: plain))
        #expect(!RedirectGuard.contentLeavesHttps(hasContent: true, from: plain, to: secure))
    }

    /// A proof of purchase goes to one service: not even a redirect on the same host is followed.
    @Test func withoutRedirectsEveryRedirectIsTheResult() async throws {
        let from = try #require(URL(string: "https://a.test/in")), to = try #require(URL(string: "https://a.test/other"))
        var first = URLRequest(url: from)
        first.httpMethod = "POST"
        first.httpBody = Data("{}".utf8)
        var next = first
        next.url = to
        let task = URLSession.shared.dataTask(with: first)
        defer { task.cancel() }
        for status in [301, 302, 303, 307, 308] {
            let answer = try #require(HTTPURLResponse(url: from, statusCode: status, httpVersion: nil, headerFields: nil))
            let followed = await RedirectGuard(noRedirects: true).urlSession(
                URLSession.shared, task: task, willPerformHTTPRedirection: answer, newRequest: next)
            #expect(followed == nil, "\(status)")
            let usual = await RedirectGuard().urlSession(
                URLSession.shared, task: task, willPerformHTTPRedirection: answer, newRequest: next)
            #expect(usual != nil, "\(status)")
        }
    }

    /// Content is for the server it was sent to: another one is not followed where the method stays (307, 308).
    @Test(arguments: [("https://a.test/in", "https://b.test/in", false), ("https://a.test/in", "https://a.test:8443/in", false),
                      ("http://a.test/in", "http://www.a.test/in", false), ("https://a.test/in", "https://a.test/other", true),
                      ("http://a.test:8096/in", "https://a.test/in", true)])
    func contentStaysWithItsServer(_ from: String, _ to: String, _ goes: Bool) async throws {
        var first = URLRequest(url: try #require(URL(string: from)))
        first.httpMethod = "POST"
        first.httpBody = Data("{}".utf8)
        let task = URLSession.shared.dataTask(with: first)
        defer { task.cancel() }
        for status in [307, 308] {
            var next = first
            next.url = URL(string: to)
            let answer = try #require(HTTPURLResponse(url: first.url!, statusCode: status, httpVersion: nil, headerFields: nil))
            let followed = await RedirectGuard().urlSession(
                URLSession.shared, task: task, willPerformHTTPRedirection: answer, newRequest: next)
            #expect((followed != nil) == goes, "\(status)")
        }
        // As a GET it has no content any more.
        let answer = try #require(HTTPURLResponse(url: first.url!, statusCode: 303, httpVersion: nil, headerFields: nil))
        let followed = await RedirectGuard().urlSession(
            URLSession.shared, task: task, willPerformHTTPRedirection: answer, newRequest: URLRequest(url: try #require(URL(string: to))))
        #expect(followed != nil)
    }

    /// With 301 and 302 a changing call stays what it was only where the own server leads from http to https.
    @Test(arguments: [("http://a.test:8096/in", "https://a.test/in", 301, true), ("http://a.test/in", "https://A.test/in", 302, true),
                      ("http://a.test/in", "https://a.test/in", 303, false), ("http://a.test/in", "https://b.test/in", 301, false),
                      ("https://a.test/in", "http://a.test/in", 302, false), ("http://a.test/in", "http://a.test/other", 302, false)])
    func aChangingCall(_ from: String, _ to: String, _ status: Int, _ stays: Bool) async throws {
        var first = URLRequest(url: try #require(URL(string: from)))
        first.httpMethod = "POST"
        first.httpBody = Data("{}".utf8)
        first.setValue("application/json", forHTTPHeaderField: "Content-Type")
        let task = URLSession.shared.dataTask(with: first)
        defer { task.cancel() }
        let answer = try #require(HTTPURLResponse(url: first.url!, statusCode: status, httpVersion: nil, headerFields: nil))
        let next = URLRequest(url: try #require(URL(string: to)))
        for keepMethod in [false, true] {
            let followed = await RedirectGuard(keepMethod: keepMethod).urlSession(
                URLSession.shared, task: task, willPerformHTTPRedirection: answer, newRequest: next)
            #expect(followed?.httpBody == (stays ? first.httpBody : nil))
            #expect(followed?.value(forHTTPHeaderField: "Content-Type") == (stays ? "application/json" : nil))
            // `keepMethod`: the answer itself is the result rather than a GET. So it is where the way leaves https.
            #expect(followed?.httpMethod == (stays ? "POST" : keepMethod || from.hasPrefix("https:") ? nil : "GET"))
        }
    }

    /// The delegate itself, asked as `URLSession` asks it: a 307 from https to http.
    @Test func aRedirectWithContentFromHttpsToHttpIsTheResult() async throws {
        let secure = try #require(URL(string: "https://a.test/in")), plain = try #require(URL(string: "http://a.test/in"))
        let answer = try #require(HTTPURLResponse(url: secure, statusCode: 307, httpVersion: nil, headerFields: nil))
        for (method, body) in [("POST", Data("{}".utf8)), ("GET", nil)] as [(String, Data?)] {
            var first = URLRequest(url: secure)
            first.httpMethod = method
            first.httpBody = body
            var next = first
            next.url = plain
            // Never started: no request goes out.
            let task = URLSession.shared.dataTask(with: first)
            let followed = await RedirectGuard(keepMethod: true).urlSession(
                URLSession.shared, task: task, willPerformHTTPRedirection: answer, newRequest: next)
            #expect((followed == nil) == (body != nil))
            task.cancel()
        }
    }
}
