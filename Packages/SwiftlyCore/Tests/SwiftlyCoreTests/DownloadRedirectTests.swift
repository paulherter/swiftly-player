import Foundation
import Synchronization
import Testing

@testable import JellyfinKit
@testable import SwiftlyCore

/// A download whose server redirects: what each server gets, and the title arrives.
/// Two servers on this machine, an ordinary session instead of the app's background session, a folder of its own.
@Suite("Downloads at a redirect", .serialized)
struct DownloadRedirectTests {
    private static let size = 3_000_000

    /// The transfer layer with a server that has own headers (or none), and everything it told the core.
    private final class Bench: Sendable {
        let host: URLSessionDownloadHost
        let folder: URL
        private let intents: Mutex<[DownloadsIntent]>

        init(gate: Bool = true) throws {
            let folder = FileManager.default.temporaryDirectory.appendingPathComponent("redirect-\(UUID().uuidString)", isDirectory: true)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            self.folder = folder
            let told = Told()
            host = URLSessionDownloadHost(
                hooks: DownloadHostHooks(
                    address: { _, _, _, _ in throw URLError(.badURL) }, subtitles: { _, _ in true }, sections: { _ in nil },
                    successor: { _, _ in nil },
                    prepare: { if gate, $0.url?.host == "127.0.0.1" { $0.setValue("made-up", forHTTPHeaderField: "X-Gate") } },
                    failureText: { _ in "text" }),
                configuration: .ephemeral, folder: { folder }, heard: { told.add($0) })
            intents = Mutex([])
            told.bench = self
        }

        private final class Told: @unchecked Sendable {
            weak var bench: Bench?
            func add(_ intent: DownloadsIntent) { bench?.intents.withLock { $0.append(intent) } }
        }

        deinit {
            host.session.invalidateAndCancel()
            try? FileManager.default.removeItem(at: folder)
        }

        /// Waits for the first intent `pick` wants, at most ten seconds.
        func first<Value>(_ pick: (DownloadsIntent) -> Value?) async -> Value? {
            for _ in 0 ..< 500 {
                let told = intents.withLock { $0 }
                for intent in told { if let hit = pick(intent) { return hit } }
                try? await Task.sleep(for: .milliseconds(20))
            }
            return nil
        }

        func finished(_ generation: Int64 = 1) async -> Int64? {
            await first { if case .transferFinished(_, generation, _, true, let size) = $0 { size } else { nil } }
        }

        func loadedSomething() async -> Bool {
            await first { if case .transferProgress(_, _, _, let loaded, _, _) = $0, loaded > 0 { true } else { nil } } ?? false
        }

        func resumeData(_ generation: Int64) async -> Data? {
            await first { if case .resumeData(_, generation, let data) = $0 { data } else { nil } }
        }

        var refused: Bool { intents.withLock { $0.contains { if case .transferRejected = $0 { true } else { false } } } }
    }

    /// The other server's file, slow enough to be stopped on the way.
    private static func file(slow: Bool = false) -> FileServer.Answer {
        FileServer.Answer(status: 200, body: Data(count: size), pause: slow ? 0.03 : 0)
    }

    private func redirecting(to other: FileServer) throws -> FileServer {
        try FileServer { _ in .to("http://localhost:\(other.port)/file") }
    }

    @Test func aDownloadOverAnotherServer() async throws {
        let other = try FileServer { _ in Self.file() }, own = try redirecting(to: other)
        let bench = try Bench()
        bench.host.startTransfer(id: "a", generation: 1, file: "a.mkv", address: own.address, resume: nil)
        #expect(await bench.finished() == Int64(Self.size))
        #expect(own.seen.first?.names.contains("x-gate") == true)
        #expect(!other.seen.isEmpty)
        #expect(other.seen.allSatisfy { !$0.names.contains("x-gate") })
    }

    /// What the other server's address needs arrives.
    @Test func theAddressForTheOtherServer() async throws {
        let other = try FileServer { _ in Self.file() }
        let own = try FileServer { .to("http://localhost:\(other.port)/file?\($0.query)&sig=a%2fb") }
        let bench = try Bench()
        bench.host.startTransfer(id: "a", generation: 1, file: "a.mkv", address: own.address + "?ApiKey=made-up-1&static=true", resume: nil)
        #expect(await bench.finished() == Int64(Self.size))
        #expect(own.seen.first?.query == "ApiKey=made-up-1&static=true")
        #expect(!other.seen.isEmpty)
        #expect(other.seen.allSatisfy { $0.query == "static=true&sig=a%2fb" })
    }

    @Test func onTheOwnServerTheyStay() async throws {
        let own = try FileServer { $0.path == "/moved" ? Self.file() : .to("/moved") }
        let bench = try Bench()
        bench.host.startTransfer(id: "a", generation: 1, file: "a.mkv", address: own.address, resume: nil)
        #expect(await bench.finished() == Int64(Self.size))
        #expect(own.seen.allSatisfy { $0.names.contains("x-gate") })
    }

    /// Without any access there is nothing to keep back: one request, the system follows by itself.
    @Test func withoutAccessNothingIsAskedFirst() async throws {
        let other = try FileServer { _ in Self.file() }, own = try redirecting(to: other)
        let bench = try Bench(gate: false)
        bench.host.startTransfer(id: "a", generation: 1, file: "a.mkv", address: own.address, resume: nil)
        #expect(await bench.finished() == Int64(Self.size))
        #expect(own.seen.count == 1 && other.seen.count == 1)
    }

    /// A converted file starts being made with its first GET: the question before it is a HEAD.
    @Test func aConvertedFileIsAskedForOnlyOnce() async throws {
        let own = try FileServer { _ in Self.file() }
        let bench = try Bench()
        bench.host.startTransfer(id: "a", generation: 1, file: "a.mp4", address: own.address + "?static=false", resume: nil)
        #expect(await bench.finished() == Int64(Self.size))
        #expect(own.seen.filter { $0.method == "GET" }.count == 1)
    }

    /// The own server knows no HEAD: that says nothing about the way, the GET shows that it leads elsewhere.
    @Test func aRefusedHeadIsAskedAgainWithAGet() async throws {
        let other = try FileServer { _ in Self.file() }
        let own = try FileServer { $0.method == "HEAD" ? .init(status: 405) : .to("http://localhost:\(other.port)/file") }
        let bench = try Bench()
        bench.host.startTransfer(id: "a", generation: 1, file: "a.mp4", address: own.address + "?static=false", resume: nil)
        #expect(await bench.finished() == Int64(Self.size))
        #expect(own.seen.map(\.method) == ["HEAD", "GET"])
        #expect(own.seen.last?.names.contains("range") == true, "only the question, never the transfer")
        #expect(!other.seen.isEmpty)
        #expect(other.seen.allSatisfy { !$0.names.contains("x-gate") })
    }

    /// No answer shows the way: nothing is loaded with the headers, and the title is tried again later with what it had.
    @Test(arguments: [("?static=false", 405), ("?static=true", 405), ("?static=true", 503)])
    func anUnclearWayIsTriedAgainLater(_ query: String, _ status: Int) async throws {
        let own = try FileServer { _ in .init(status: status) }
        let bench = try Bench(), had = Data("had".utf8)
        bench.host.startTransfer(id: "a", generation: 1, file: "a.mp4", address: own.address + query, resume: had)
        let kept = await bench.first { if case .transferFailed("a", 1, _, _, let resume) = $0 { resume == had } else { nil } }
        #expect(kept == true)
        #expect(!bench.refused)
        #expect(own.seen.allSatisfy { $0.method == "HEAD" || $0.names.contains("range") })
    }

    /// The server says no to the title itself: refused at once, as without own headers.
    @Test(arguments: [401, 403, 404, 410]) func aTitleThatIsGoneIsRefused(_ status: Int) async throws {
        let own = try FileServer { _ in .init(status: status) }
        let bench = try Bench()
        bench.host.startTransfer(id: "a", generation: 1, file: "a.mkv", address: own.address, resume: nil)
        #expect(await bench.first { if case .transferRejected("a", 1, _, _) = $0 { true } else { nil } } == true)
        #expect(own.seen.count == 1, "only the question went out")
    }

    /// No own headers, only the token in the address, as with most servers: asked first, too. Converted or not.
    @Test(arguments: ["static=true", "static=false"]) func aTokenInTheAddressIsReasonEnoughToAsk(_ kind: String) async throws {
        let other = try FileServer { _ in Self.file() }
        let own = try FileServer { .to("http://localhost:\(other.port)/file?\($0.query)") }
        let bench = try Bench(gate: false)
        bench.host.startTransfer(id: "a", generation: 1, file: "a.mkv", address: own.address + "?\(kind)&ApiKey=made-up-1", resume: nil)
        #expect(await bench.finished() == Int64(Self.size))
        #expect(own.seen.map(\.method) == [kind == "static=true" ? "GET" : "HEAD"])
        #expect(!other.seen.isEmpty)
        #expect(other.seen.allSatisfy { $0.query == kind })
    }

    /// The other server's address has a token of its own: that is no reason to start anew.
    @Test func withATokenInTheAddressItGoesOnThere() async throws {
        let other = try FileServer { _ in Self.file(slow: true) }
        let own = try FileServer { _ in .to("http://localhost:\(other.port)/file?token=theirs-0001") }
        let bench = try Bench(gate: false), address = own.address + "?static=true&ApiKey=made-up-1"
        bench.host.startTransfer(id: "a", generation: 1, file: "a.mkv", address: address, resume: nil)
        try #require(await bench.loadedSomething())
        bench.host.cancelTransfer(id: "a", taskGeneration: 1, newGeneration: 2, wantResumeData: true)
        let data = try #require(await bench.resumeData(2))
        bench.host.startTransfer(id: "a", generation: 3, file: "a.mkv", address: address, resume: data)
        #expect(await bench.finished(3) == Int64(Self.size))
        #expect(other.seen.last?.names.contains("range") == true, "it went on, not from the start")
        #expect(own.seen.count == 2, "asked again")
        #expect(other.seen.allSatisfy { $0.query == "token=theirs-0001" })
    }

    /// On the own server a paused title goes on as before.
    @Test func withATokenInTheAddressItGoesOnAtTheOwnServer() async throws {
        let own = try FileServer { _ in Self.file(slow: true) }
        let bench = try Bench(gate: false), address = own.address + "?static=true&ApiKey=made-up-1"
        bench.host.startTransfer(id: "a", generation: 1, file: "a.mkv", address: address, resume: nil)
        try #require(await bench.loadedSomething())
        bench.host.cancelTransfer(id: "a", taskGeneration: 1, newGeneration: 2, wantResumeData: true)
        let data = try #require(await bench.resumeData(2))
        bench.host.startTransfer(id: "a", generation: 3, file: "a.mkv", address: address, resume: data)
        #expect(await bench.finished(3) == Int64(Self.size))
        // Question, transfer, question, transfer: the last one asks for the rest only.
        #expect(own.seen.map { $0.names.contains("range") } == [true, false, true, true])
    }

    @Test func pausedAtTheOtherServerItGoesOnThere() async throws {
        let other = try FileServer { _ in Self.file(slow: true) }, own = try redirecting(to: other)
        let bench = try Bench()
        bench.host.startTransfer(id: "a", generation: 1, file: "a.mkv", address: own.address, resume: nil)
        try #require(await bench.loadedSomething())
        bench.host.cancelTransfer(id: "a", taskGeneration: 1, newGeneration: 2, wantResumeData: true)
        let data = try #require(await bench.resumeData(2))
        bench.host.startTransfer(id: "a", generation: 3, file: "a.mkv", address: own.address, resume: data)
        #expect(await bench.finished(3) == Int64(Self.size))
        #expect(other.seen.last?.names.contains("range") == true, "it went on, not from the start")
        #expect(other.seen.allSatisfy { !$0.names.contains("x-gate") })
    }

    /// Resume data of an older version: the title starts anew.
    @Test func oldResumeDataStartsAnew() async throws {
        let other = try FileServer { _ in Self.file(slow: true) }, own = try redirecting(to: other)
        let bench = try Bench()
        let old = URLSession(configuration: .ephemeral)
        var request = URLRequest(url: try #require(URL(string: own.address)))
        request.setValue("made-up", forHTTPHeaderField: "X-Gate")
        let task = old.downloadTask(with: request)
        task.resume()
        for _ in 0 ..< 300 where task.countOfBytesReceived < 200_000 { try await Task.sleep(for: .milliseconds(20)) }
        let data = try #require(await task.cancelByProducingResumeData())
        let before = other.seen.count
        bench.host.startTransfer(id: "a", generation: 1, file: "a.mkv", address: own.address, resume: data)
        #expect(await bench.finished() == Int64(Self.size))
        #expect(other.seen.dropFirst(before).allSatisfy { !$0.names.contains("x-gate") })
        old.invalidateAndCancel()
    }

    /// The other server's address ran out while the title was paused: not refused but tried again, from the start.
    @Test func anAddressThatRanOutIsAskedForAgain() async throws {
        let turn = Mutex(0)
        let other = try FileServer { request in
            request.path == "/file1" && turn.withLock({ $0 }) > 0 ? .init(status: 403, body: Data("gone".utf8)) : Self.file(slow: true)
        }
        let own = try FileServer { _ in .to("http://localhost:\(other.port)/file\(turn.withLock { $0 } + 1)") }
        let bench = try Bench()
        bench.host.startTransfer(id: "a", generation: 1, file: "a.mkv", address: own.address, resume: nil)
        try #require(await bench.loadedSomething())
        bench.host.cancelTransfer(id: "a", taskGeneration: 1, newGeneration: 2, wantResumeData: true)
        let data = try #require(await bench.resumeData(2))
        turn.withLock { $0 = 1 }
        bench.host.startTransfer(id: "a", generation: 3, file: "a.mkv", address: own.address, resume: data)
        let again = await bench.first { if case .transferFailed(_, 3, _, _, let resume) = $0 { resume == nil } else { nil } }
        #expect(again == true)
        #expect(!bench.refused)
        // What the core does next.
        bench.host.startTransfer(id: "a", generation: 4, file: "a.mkv", address: own.address, resume: nil)
        #expect(await bench.finished(4) == Int64(Self.size))
    }

    /// The app was ended meanwhile: the new process knows the task only by what hangs on it.
    @Test func afterARestartTheTaskIsStillKnown() async throws {
        let open = Mutex(false)
        let other = try FileServer { _ in
            while !open.withLock({ $0 }) { Thread.sleep(forTimeInterval: 0.02) }
            return .init(status: 403, body: Data("gone".utf8))
        }
        defer { open.withLock { $0 = true } }
        let own = try redirecting(to: other)
        let bench = try Bench(), later = try Bench()
        bench.host.startTransfer(id: "a", generation: 7, file: "u1-a.mkv", address: own.address, resume: nil)
        for _ in 0 ..< 300 where other.seen.isEmpty { try await Task.sleep(for: .milliseconds(20)) }
        // The core reads this line itself; it stays as it was.
        let sep = "\u{1F}"
        let host = bench.host
        let running = await Task.detached { host.runningTransfers() }.value
        #expect(running.map(\.description) == ["a\(sep)7\(sep)u1-a.mkv"])
        let task = try #require(await bench.host.session.allTasks.first as? URLSessionDownloadTask)
        open.withLock { $0 = true }
        for _ in 0 ..< 300 where task.response == nil { try await Task.sleep(for: .milliseconds(20)) }
        later.host.urlSession(bench.host.session, downloadTask: task, didFinishDownloadingTo: later.folder.appendingPathComponent("none"))
        let again = await later.first { if case .transferFailed("a", 7, "u1-a.mkv", _, let resume) = $0 { resume == nil } else { nil } }
        #expect(again == true)
        #expect(!later.refused)
    }

    /// Paused before the transfer had begun: nothing starts, and what was there of the title is handed back.
    @Test func pausedBeforeItBeganNothingIsLost() async throws {
        let other = try FileServer { _ in Self.file(slow: true) }
        let held = Mutex(false)
        let own = try FileServer { _ in
            while held.withLock({ $0 }) { Thread.sleep(forTimeInterval: 0.02) }
            return .to("http://localhost:\(other.port)/file")
        }
        let bench = try Bench()
        bench.host.startTransfer(id: "a", generation: 1, file: "a.mkv", address: own.address, resume: nil)
        try #require(await bench.loadedSomething())
        bench.host.cancelTransfer(id: "a", taskGeneration: 1, newGeneration: 2, wantResumeData: true)
        let data = try #require(await bench.resumeData(2))
        held.withLock { $0 = true }
        defer { held.withLock { $0 = false } }
        let before = other.seen.count
        bench.host.startTransfer(id: "a", generation: 3, file: "a.mkv", address: own.address, resume: data)
        bench.host.cancelTransfer(id: "a", taskGeneration: 3, newGeneration: 4, wantResumeData: true)
        #expect(await bench.resumeData(4) != nil)
        held.withLock { $0 = false }
        try await Task.sleep(for: .milliseconds(300))
        #expect(other.seen.count == before)
    }

    /// The own server is away at the start: the title waits for it, as the background session does.
    @Test func aServerThatIsAwayIsWaitedFor() async throws {
        let gone = try FileServer { _ in Self.file() }
        let port = gone.port
        gone.stop()
        let bench = try Bench()
        bench.host.startTransfer(id: "a", generation: 1, file: "a.mkv", address: "http://127.0.0.1:\(port)/file", resume: nil)
        try await Task.sleep(for: .milliseconds(500))
        let back = try FileServer(port: port) { _ in Self.file() }
        #expect(await bench.finished() == Int64(Self.size))
        #expect(!back.seen.isEmpty)
    }
}

/// A small file server on 127.0.0.1 that keeps method, path and header names of every request, one thread per connection.
private final class FileServer: @unchecked Sendable {
    struct Request { let method: String; let path: String; let query: String; let names: Set<String> }
    struct Answer {
        var status = 200
        var location: String?
        var body = Data()
        /// Seconds between two pieces of the body.
        var pause: TimeInterval = 0
        static func to(_ address: String) -> Answer { Answer(status: 302, location: address) }
    }

    let port: UInt16
    private let requests = Mutex<[Request]>([])
    private let end = End()
    var seen: [Request] { requests.withLock { $0 } }
    var address: String { "http://127.0.0.1:\(port)/in" }

    init(port wished: UInt16 = 0, _ answer: @escaping @Sendable (Request) -> Answer) throws {
        let grip: Plug.Handle
        (grip, port) = try #require(Plug.eavesdrop(preferred: wished))
        Thread { [weak self, end] in
            defer { Plug.close(grip); end.closed.signal() }
            while let connection = Plug.acceptConnection(grip) {
                if end.asked.withLock({ $0 }) { Plug.close(connection); return }
                Thread {
                    defer { Plug.close(connection) }
                    Plug.readDeadline(connection, seconds: 5)
                    guard let head = JellyfinKit.RequestHeader.read(connection) else { return }
                    let path = head.target.split(separator: "?").first.map(String.init) ?? head.target
                    let query = String(head.target.dropFirst(path.count + 1))
                    let request = Request(method: head.procedure, path: path, query: query, names: Set(head.headers.keys))
                    self?.requests.withLock { $0.append(request) }
                    Self.send(answer(request), to: connection, range: head.headers["range"], head: request.method == "HEAD")
                }.start()
            }
        }.start()
    }

    private static func send(_ answer: Answer, to connection: Plug.Handle, range: String?, head: Bool) {
        var from = 0, end = answer.body.count
        var status = answer.status
        if status == 200, let range = range?.split(separator: "=").last {
            let ends = range.split(separator: "-", omittingEmptySubsequences: false)
            from = Int(ends[0]) ?? 0
            if ends.count > 1, let last = Int(ends[1]) { end = min(end, last + 1) }
            status = 206
        }
        var text = "HTTP/1.1 \(status) Answer\r\nConnection: close\r\nAccept-Ranges: bytes\r\nETag: \"e\"\r\nContent-Length: \(end - from)\r\n"
        if status == 206 { text += "Content-Range: bytes \(from)-\(end - 1)/\(answer.body.count)\r\n" }
        if let location = answer.location { text += "Location: \(location)\r\n" }
        guard Plug.dispatch(connection, Data((text + "\r\n").utf8)), !head else { return }
        while from < end {
            let next = min(from + 100_000, end)
            guard Plug.dispatch(connection, answer.body.subdata(in: from ..< next)) else { return }
            from = next
            if answer.pause > 0 { Thread.sleep(forTimeInterval: answer.pause) }
        }
    }

    private final class End: Sendable {
        let asked = Mutex(false)
        let closed = DispatchSemaphore(value: 0)
    }

    /// The thread closes the socket, woken by a last connection: closed from here, the number could already belong to the next
    /// server while the thread still waits on it, and would take that one's request.
    func stop() {
        guard end.asked.withLock({ let was = $0; $0 = true; return !was }), let last = Plug.linkUp(port: port) else { return }
        Plug.close(last)
        _ = end.closed.wait(timeout: .now() + 5)
    }
    deinit { stop() }
}
