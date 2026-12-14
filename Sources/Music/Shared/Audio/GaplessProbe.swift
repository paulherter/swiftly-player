#if DEBUG
import Foundation
import SwiftlyMusicCore

/// DEBUG only, off unless the app is launched with `-SwiftlyGaplessProbe` (gate `Werkzeuge/music-real-play.sh`): records the PCM the
/// engine hands to the renderer from 2 s before to 2 s after the first track change (a new `item` number) and writes it to
/// `Documents/gapless-probe.f32` (interleaved Float32) plus `gapless-probe.json` (`rate`, `channels`, `joint_frame`, `injected_ms`).
/// The scripted run is silent (renderer volume 0), the samples are taken before that. Test switch: env `SWIFTLY_GAPLESS_INJECT_MS=200`
/// puts that much real silence into the stream at the joint (to prove the gate can fail). Called only on the sink's serial queue.
enum GaplessProbe {
    private static let on = ProcessInfo.processInfo.arguments.contains("-SwiftlyGaplessProbe")
    private static let injectMs = Int(ProcessInfo.processInfo.environment["SWIFTLY_GAPLESS_INJECT_MS"] ?? "") ?? 0
    nonisolated(unsafe) private static var lastItem: UInt64?
    nonisolated(unsafe) private static var window: [Float] = []
    nonisolated(unsafe) private static var joint = -1
    nonisolated(unsafe) private static var done = false

    /// Looks at one block on its way to the renderer; returns silence to enqueue in front of it (only with the inject switch).
    static func observe(_ block: PcmBlock) -> PcmBlock? {
        guard on, !done else { return nil }
        let ch = Int(block.format.channels), rate = Int(block.format.rate)
        let span = 2 * rate * ch
        var gap: PcmBlock?
        if let last = lastItem, last != block.item, joint < 0 {
            joint = window.count
            if injectMs > 0 {
                var silence = block
                silence.frames = UInt32(rate * injectMs / 1000)
                silence.samples = [Float](repeating: 0, count: Int(silence.frames) * ch)
                window += silence.samples
                gap = silence
            }
        }
        lastItem = block.item
        window += block.samples
        if joint < 0 {
            if window.count > span { window.removeFirst(window.count - span) }
        } else if window.count - joint >= span {
            done = true
            write(rate: rate, channels: ch)
        }
        return gap
    }

    private static func write(rate: Int, channels: Int) {
        guard let dir = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first else { return }
        let data = window.withUnsafeBufferPointer { Data(buffer: $0) }
        try? data.write(to: dir.appendingPathComponent("gapless-probe.f32"))
        let meta = "{\"rate\":\(rate),\"channels\":\(channels),\"joint_frame\":\(joint / channels),\"injected_ms\":\(injectMs)}"
        try? meta.write(to: dir.appendingPathComponent("gapless-probe.json"), atomically: true, encoding: .utf8)
        window = []
    }
}
#endif
