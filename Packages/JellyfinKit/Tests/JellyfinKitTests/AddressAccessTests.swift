import Foundation
import Testing
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import JellyfinKit

/// The sign-in in an address stays with the own server, and nothing else of the address changes. All values are made up.
@Suite("Access in a redirected address")
struct AddressAccessTests {
    private func cleaned(_ goal: String, from first: String = "https://own.test/a", headers: [String: String] = [:]) throws -> String {
        var request = URLRequest(url: try #require(URL(string: first)))
        for (name, value) in headers { request.setValue(value, forHTTPHeaderField: name) }
        return AddressAccess.without(try #require(URL(string: goal)), sentBy: request).absoluteString
    }

    @Test(arguments: ["ApiKey", "api_key", "X-Plex-Token", "x-emby-token"])
    func whatOurAddressCarried(_ name: String) throws {
        let first = "https://own.test/a?static=true&\(name)=made-up-1&tag=t"
        #expect(try cleaned("https://other.test/a?static=true&\(name)=made-up-1&tag=t", from: first) == "https://other.test/a?static=true&tag=t")
        #expect(try cleaned("https://other.test/a?\(name)=made-up-1#part", from: first) == "https://other.test/a#part")
        #expect(try cleaned("https://other.test/a?key=made-up-1&b=2", from: first) == "https://other.test/a?b=2", "under another name")
    }

    /// The secret of a Quick Connect code and the PIN of a Plex profile, also as short as a PIN is.
    @Test(arguments: [("secret", "made-up-1"), ("Secret", "made-up-1"), ("pin", "0417")])
    func whatASignInCarries(_ name: String, _ value: String) throws {
        let first = "https://own.test/a?b=2&\(name)=\(value)"
        #expect(try cleaned("https://other.test/a?b=2&\(name)=\(value)", from: first) == "https://other.test/a?b=2")
        #expect(try cleaned("https://other.test/a?b=2&key=\(value)", from: first) == "https://other.test/a?b=2", "under another name")
        #expect(AddressAccess.isIn(URL(string: first)))
    }

    @Test(arguments: [
        ["X-Plex-Token": "made-up-1"], ["X-Emby-Token": "made-up-1"], ["Cookie": "a=1; connect.sid=made-up-1"],
        ["Authorization": "Bearer made-up-1"], ["X-Gate": "made-up-1"],
        ["Authorization": "MediaBrowser Client=\"Swiftly\", Token=\"made-up-1\", Version=\"1\""],
    ])
    func whatAHeaderCarried(_ headers: [String: String]) throws {
        #expect(try cleaned("https://other.test/a?a=1&t=made-up-1&b=2", headers: headers) == "https://other.test/a?a=1&b=2")
    }

    @Test func writtenDifferentlyItIsTheSameValue() throws {
        #expect(try cleaned("https://other.test/a?t=a%2Fb%3D%3D&c=1", from: "https://own.test/a?ApiKey=a/b==") == "https://other.test/a?c=1")
    }

    /// A sign-in page gets the whole address it came from: as it is, encoded once or twice, also with a lone `%` next to it.
    @Test(arguments: [
        "rd=https://own.test/a?ApiKey=made/up-01", "rd=https%3A%2F%2Fown.test%2Fa%3FApiKey%3Dmade%2Fup-01",
        "rd=https%3a%2f%2fown.test%2fa%3fApiKey%3dmade%252fup-01%26tag%3dt", "rd=https%253A%252F%252Fown.test%252Fa%253FApiKey%253Dmade%25252Fup-01",
        "state=100%25%20https%3A%2F%2Fown.test%2F%3FApiKey%3Dmade%252Fup-01", "https%3A%2F%2Fown.test%2Fa%3FApiKey%3Dmade%252Fup-01",
    ])
    func insideAnotherValueTheWholeParameterGoes(_ piece: String) throws {
        let first = "https://own.test/a?ApiKey=made/up-01"
        #expect(try cleaned("https://login.test/in?rm=GET&\(piece)", from: first) == "https://login.test/in?rm=GET")
        #expect(try cleaned("https://login.test/in?\(piece)#x", from: first) == "https://login.test/in#x")
    }

    /// Under eight characters it goes only where it is the whole value.
    @Test func aShortValueInsideAnotherOneStays() throws {
        let first = "https://own.test/a?ApiKey=abc1234"
        #expect(try cleaned("https://other.test/a?sig=xabc1234x&k=abc1234", from: first) == "https://other.test/a?sig=xabc1234x")
        #expect(try cleaned("https://other.test/a?sig=xabc12345x&k=1", from: "https://own.test/a?ApiKey=abc12345") == "https://other.test/a?k=1")
    }

    /// The signature covers the exact spelling: order, upper and lower case, `+`, `%20`, empty pieces.
    @Test func aSignedAddressStaysByteForByte() throws {
        let signed = "X-Amz-Credential=AK%2f1%2Fs3&&b=a+b%20c&X-Amz-Signature=0aF%3D&empty=&flag&u=%C3%BC&token=theirs"
        let first = "https://own.test/a?ApiKey=made-up-1"
        #expect(try cleaned("https://other.test/x%2Fy?\(signed)", from: first) == "https://other.test/x%2Fy?\(signed)")
        #expect(try cleaned("https://other.test/x%2Fy?\(signed)&ApiKey=made-up-1", from: first) == "https://other.test/x%2Fy?\(signed)")
    }

    /// A parameter that happens to hold what a header says about the device or the request is no access.
    @Test func whatOnlyDescribesTheRequestStays() throws {
        let headers = ["X-Plex-Client-Identifier": "device-0001", "User-Agent": "Swiftly/1.2.0", "X-Mode": "1",
                       "Authorization": "MediaBrowser Client=\"Swiftly\", DeviceId=\"device-0001\", Token=\"made-up-1\""]
        let goal = "https://other.test/a?client=device-0001&agent=Swiftly/1.2.0&mode=1&app=Swiftly"
        #expect(try cleaned(goal, headers: headers) == goal)
    }

    @Test func withoutAccessNothingChanges() throws {
        for goal in ["https://other.test/a", "https://other.test/a?", "https://other.test/a?token=theirs"] {
            #expect(try cleaned(goal, from: "https://own.test/a?ApiKey=&x=1") == goal)
        }
    }
}
