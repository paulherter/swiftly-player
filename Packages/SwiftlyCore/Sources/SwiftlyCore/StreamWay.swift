import Foundation
import enum JellyfinKit.AddressAccess

/// Where the player opens a title: asked before it opens, as a download does (``DownloadWay``), because the player follows
/// redirects by itself. The own server keeps address and headers; another server is opened directly at its own address.
public struct StreamWay: Sendable, Equatable {
    public let address: URL
    public let headers: [String: String]
    /// The own server leads to another one.
    public let elsewhere: Bool

    /// `converted`: the server converts the title. `live`: a channel.
    public static func find(_ address: URL, headers: [String: String], converted: Bool = false, live: Bool = false) async -> StreamWay {
        let same = StreamWay(address: address, headers: headers, elsewhere: false)
        guard ["http", "https"].contains(address.scheme?.lowercased() ?? "") else { return same }
        var question = URLRequest(url: address)
        for (name, value) in headers {
            // They are the user's own.
            AddressAccess.ownHeader(name, value)
            question.setValue(value, forHTTPHeaderField: name)
        }
        guard DownloadWay.carriesAccess(question) else { return same }
        if address.lastPathComponent.lowercased() == "master.m3u8" {
            // Only names the playlists and starts nothing: the conversion begins with what it names.
        } else if converted || live || ["m3u8", "mpd"].contains(address.pathExtension.lowercased()) {
            // The first request starts a conversion or takes a tuner: one more would do that twice.
            return same
        } else {
            question.setValue("bytes=0-0", forHTTPHeaderField: "Range")
        }
        question.cachePolicy = .reloadIgnoringLocalCacheData
        question.timeoutInterval = 10
        // No answer or an error: the player opens the title as ever and says what is wrong.
        guard let goal = try? await DownloadWay.ask(question).goal else { return same }
        return StreamWay(address: goal, headers: [:], elsewhere: true)
    }
}
