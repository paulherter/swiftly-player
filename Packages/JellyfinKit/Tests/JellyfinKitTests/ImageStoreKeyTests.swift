import Foundation
import Testing
@testable import JellyfinKit

@Suite("Bildablage-Schlüssel")
struct ImageStoreKeyTests {

    @Test("Host, Port und Zugang fallen weg, tag bleibt")
    func withoutHostAndAccess() {
        let atHome = URL(string: "http://192.168.1.5:8096/Items/abc/Images/Primary?fillHeight=600&tag=f00&ApiKey=geheim")!
        let onTheGo = URL(string: "https://tv.example.org/Items/abc/Images/Primary?fillHeight=600&tag=f00&api_key=anders")!
        let a = ImageStoreKey.of(atHome)
        #expect(a == "/Items/abc/Images/Primary?fillHeight=600&tag=f00")
        #expect(a == ImageStoreKey.of(onTheGo))
    }

    @Test("Ein anderer tag ist ein anderes Bild")
    func tagCounts() {
        let alt = URL(string: "https://s/Items/abc/Images/Primary?tag=1")!
        let new = URL(string: "https://s/Items/abc/Images/Primary?tag=2")!
        #expect(ImageStoreKey.of(alt) != ImageStoreKey.of(new))
    }

    @Test func aPlexPictureWithItsTime() {
        func key(_ base: String, _ picture: String, _ token: String) -> String? {
            ImageStoreKey.of(URL(string: "\(base)/photo/:/transcode?url=\(picture)&width=300&height=450&X-Plex-Token=\(token)")!)
        }
        let a = key("http://192.168.1.5:32400", "/library/metadata/12/thumb/1700000000", "made-up")
        #expect(a?.contains("1700000000") == true)
        #expect(a?.contains("made-up") == false)
        #expect(a == key("https://plex.example", "/library/metadata/12/thumb/1700000000", "other"))
        #expect(a != key("https://plex.example", "/library/metadata/12/thumb/1700000001", "other"))
        #expect(key("https://plex.example", "/library/metadata/12/thumb", "made-up") == nil, "stays the same when the picture changes")
    }

    @Test func aPublicPictureServer() {
        #expect(ImageStoreKey.of(URL(string: "https://image.tmdb.org/t/p/w342/abc.jpg")!) == "//image.tmdb.org/t/p/w342/abc.jpg")
        #expect(ImageStoreKey.of(URL(string: "https://elsewhere.example/t/p/w342/abc.jpg")!) == nil)
    }

    @Test("Ohne tag kein Platz auf der Platte")
    func withoutTag() {
        #expect(ImageStoreKey.of(URL(string: "https://s/Items/abc/Images/Primary?fillHeight=600")!) == nil)
        #expect(ImageStoreKey.of(URL(string: "https://s/Items/abc/Images/Primary?tag=")!) == nil)
    }
}
