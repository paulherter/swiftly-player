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
