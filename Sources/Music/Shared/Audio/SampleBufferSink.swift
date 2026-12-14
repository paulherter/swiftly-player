import AVFoundation
import CoreMedia
import SwiftlyMusicCore
import os

/// **The Apple output of the Rust audio engine.** The engine decodes and keeps one gapless stream of
/// `Float32` PCM; this sink pulls it (`PcmReader.pull`) into `CMSampleBuffer`s with contiguous
/// presentation times and hands them to an `AVSampleBufferAudioRenderer` on an
/// `AVSampleBufferRenderSynchronizer` (the documented path for custom decoders with AirPlay 2 long-form
/// audio). Pause and play are the synchronizer's rate (0 / 1); a seek or load flushes the renderer.
///
/// Everything runs on one serial queue; the engine calls in from its own threads (`start`, `stop`,
/// `set_playing`, `flush` are queued, `bufferedSeconds` waits for the queue). Nothing in here calls back
/// into the engine except `PcmReader.pull`, which only takes the reader's own lock.
final class SampleBufferSink: PcmSink, @unchecked Sendable {
    private static let log = Logger(subsystem: "de.paulherter.swiftly.music", category: "sink")

    /// Frames asked from the engine per pull (about 90 ms at 44.1 kHz).
    private static let pullFrames: UInt32 = 4096
    /// The sink keeps this much audio queued in front of the clock, no more (a seek flushes it anyway).
    private static let leadSeconds = 1.0

    private let queue = DispatchQueue(label: "de.paulherter.swiftly.music.sink", qos: .userInitiated)
    private let renderer = AVSampleBufferAudioRenderer()
    private let synchronizer = AVSampleBufferRenderSynchronizer()
    private let session: AudioSessionHost

    // Touched only on `queue`.
    private var reader: PcmReader?
    private var timer: DispatchSourceTimer?
    private var timeline = PcmTimeline()
    private var epoch: UInt64 = 0
    private var format: PcmFormat?
    private var formatDescription: CMAudioFormatDescription?
    private var wantPlaying = false
    private var drain: UUID?
    private var primed = false
    private var pulledBlocks = 0
    private var observers: [NSObjectProtocol] = []

    init(session: AudioSessionHost) {
        self.session = session
        synchronizer.addRenderer(renderer)
        synchronizer.rate = 0
        // Scripted runs on a Mac stay silent: the renderer keeps its clock but plays at volume 0.
        let info = ProcessInfo.processInfo
        if info.arguments.contains("-MusicAudioProof") || info.environment["SWIFTLY_MUTE"] != nil { renderer.volume = 0 }
        observers.append(
            NotificationCenter.default.addObserver(
                forName: .AVSampleBufferAudioRendererWasFlushedAutomatically, object: renderer, queue: nil
            ) { [weak self] _ in self?.queue.async { self?.flushedBySystem() } })
    }

    deinit { observers.forEach(NotificationCenter.default.removeObserver) }

    // MARK: PcmSink (any thread)

    func start(format: PcmFormat, reader: PcmReader) {
        queue.async { [self] in
            Self.log.notice("start rate=\(format.rate) channels=\(format.channels) bits=\(format.bits)")
            drain = nil
            wipe()
            self.reader = reader
            self.format = nil
            self.formatDescription = nil
            epoch = 0
            timeline.reset()
            primed = false
            pulledBlocks = 0
            session.prepare(sampleRate: Double(format.rate))
            startTimer()
        }
    }

    func stop() {
        queue.async { [self] in
            timer?.cancel()
            timer = nil
            // The end of the last song: the engine has handed over everything (same flush generation), but
            // up to a second is still queued; let it play out. A real stop bumped the generation: cut at once.
            let naturalEnd = reader.map { $0.epoch() == epoch } ?? false
            let tail = primed && wantPlaying ? timeline.ahead(of: synchronizer.currentTime()) : 0
            reader = nil
            wantPlaying = false
            if naturalEnd, tail > 0.05 {
                Self.log.notice("stop after the end, draining \(tail, format: .fixed(precision: 2)) s")
                let token = UUID()
                drain = token
                queue.asyncAfter(deadline: .now() + tail + 0.1) { [self] in
                    guard drain == token else { return }
                    drain = nil
                    wipe()
                    session.finish()
                }
            } else {
                Self.log.notice("stop")
                wipe()
                session.finish()
            }
        }
    }

    func setPlaying(playing: Bool) {
        queue.async { [self] in
            Self.log.notice("playing=\(playing)")
            wantPlaying = playing
            if !playing {
                synchronizer.rate = 0
            } else if primed {
                synchronizer.rate = 1
            }
        }
    }

    func flush() {
        queue.async { [self] in
            guard let reader else { return }
            let newest = reader.epoch()
            if newest != epoch {
                wipe()
                epoch = newest
            }
        }
    }

    func bufferedSeconds() -> Double {
        queue.sync { primed ? timeline.ahead(of: synchronizer.currentTime()) : 0 }
    }

    // MARK: Queue

    /// Drops everything queued in the renderer and starts the timeline over (the clock stays stopped
    /// until the first new block is in).
    private func wipe() {
        renderer.flush()
        synchronizer.setRate(0, time: .zero)
        timeline.reset()
        primed = false
    }

    private func flushedBySystem() {
        // The system dropped the queued audio (route change): the next block starts at the clock again.
        Self.log.notice("renderer flushed by the system")
        timeline.catchUp(to: synchronizer.currentTime())
    }

    private func startTimer() {
        timer?.cancel()
        let source = DispatchSource.makeTimerSource(queue: queue)
        source.schedule(deadline: .now(), repeating: .milliseconds(20), leeway: .milliseconds(5))
        source.setEventHandler { [weak self] in self?.pump() }
        timer = source
        source.resume()
    }

    private func pump() {
        guard let reader else { return }
        var rounds = 0
        while renderer.isReadyForMoreMediaData, rounds < 8 {
            rounds += 1
            let now = synchronizer.currentTime()
            if primed, timeline.ahead(of: now) > Self.leadSeconds { return }
            let block = reader.pull(maxFrames: Self.pullFrames)
            guard block.status == .data, block.frames > 0 else { return }
            if block.trackEpoch < epoch { continue }  // stale: of a load or seek that has been replaced
            if block.trackEpoch > epoch {
                wipe()
                epoch = block.trackEpoch
            }
            enqueue(block)
        }
    }

    private func enqueue(_ block: PcmBlock, probed: Bool = true) {
        #if DEBUG
        if probed, let gap = GaplessProbe.observe(block) { enqueue(gap, probed: false) }
        #endif
        if format != block.format || formatDescription == nil {
            // A different rate or channel count: the stream goes on with the new format description at the
            // same time (a tiny gap is accepted); the session asks the hardware for the new rate.
            do {
                formatDescription = try PcmSampleBuffer.formatDescription(
                    sampleRate: block.format.rate, channels: block.format.channels)
            } catch {
                Self.log.error("format \(block.format.rate)/\(block.format.channels) rejected")
                return
            }
            if format != nil { session.prepare(sampleRate: Double(block.format.rate)) }
            format = block.format
        }
        guard let formatDescription else { return }
        if primed, wantPlaying { timeline.catchUp(to: synchronizer.currentTime()) }
        let pts = timeline.place(frames: Int(block.frames), sampleRate: block.format.rate)
        do {
            let buffer = try PcmSampleBuffer.make(
                samples: block.samples, frames: Int(block.frames), format: formatDescription, pts: pts)
            renderer.enqueue(buffer)
        } catch {
            Self.log.error("sample buffer failed: \(String(describing: error), privacy: .public)")
            return
        }
        pulledBlocks += 1
        #if DEBUG
        if ProcessInfo.processInfo.arguments.contains("-MusicAudioEqProof"), pulledBlocks % 4 == 0 { Self.meter(block) }
        #endif
        if pulledBlocks == 1 || pulledBlocks % 200 == 0 {
            Self.log.notice(
                "block \(self.pulledBlocks) item=\(block.item) start=\(block.startFrame) frames=\(block.frames) epoch=\(block.trackEpoch)")
        }
        if !primed {
            primed = true
            if wantPlaying { startClock(at: pts) }
        }
        if renderer.status == .failed {
            Self.log.error("renderer failed: \(String(describing: self.renderer.error), privacy: .public)")
        }
    }

    #if DEBUG
    /// Equalizer proof only (`-MusicAudioEqProof`): level and "brightness" of what the engine hands over. `hf` is the
    /// share of the sample-to-sample difference in the level, higher = more treble; a preset change moves it.
    private static func meter(_ block: PcmBlock) {
        let samples = block.samples
        guard samples.count > 8 else { return }
        var sum = 0.0, diff = 0.0, peak: Float = 0
        let step = Int(block.format.channels)
        var i = step
        while i < samples.count {
            let x = Double(samples[i]), d = x - Double(samples[i - step])
            sum += x * x; diff += d * d
            peak = max(peak, abs(samples[i]))
            i += 1
        }
        let n = Double(samples.count - step)
        let rms = (sum / n).squareRoot()
        log.notice("[eq-proof] meter rms=\(String(format: "%.4f", rms), privacy: .public) hf=\(String(format: "%.4f", rms > 0 ? (diff / n).squareRoot() / rms : 0), privacy: .public) peak=\(String(format: "%.3f", peak), privacy: .public) start=\(block.startFrame, privacy: .public)")
    }
    #endif

    /// Starts the clock a few milliseconds from now at the time of the first queued block.
    private func startClock(at pts: CMTime) {
        let host = CMTimeAdd(CMClockGetTime(CMClockGetHostTimeClock()), CMTime(seconds: 0.05, preferredTimescale: 1000))
        synchronizer.setRate(1, time: pts, atHostTime: host)
    }
}
