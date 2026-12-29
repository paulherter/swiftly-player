// Added by Swiftly Player on 2026-12-29; not part of the upstream AetherEngine 7.58.0. Same license as the rest of this
// package (GNU LGPL version 3 with the App Store / DRM exception, see LICENSE).
import AetherLibavcodec
import AetherLibavformat
import AetherLibavutil
import Foundation

/// H.264 in AVI: which picture belongs on which presentation slot.
///
/// AVI states no presentation time. Its demuxer puts the frame index on `dts`, and `+genpts` then invents a `pts` that
/// rises packet by packet, so every reordered picture is shown at the time it was DECODED (measured in the iPad
/// simulator with `bf=3`: 135 of 280 picture changes went backwards). `VFWDecodeOrderPTSRepair` leaves H.264 alone because
/// the native route's muxer refuses packets without a timestamp, so the time has to be right, not absent.
///
/// The slots themselves are all in the file: one per coded picture, in coding order. The picture order count of the slice
/// header says which slot a picture owns, so the repair is a permutation, as `H264MatroskaSlotPermutation` does it. Three
/// things differ. The container is ALWAYS wrong here, so there is no verdict to reach and a head without B pictures decides
/// nothing. The decode time has to move back by the reorder delay, because the index AVI states is the slot itself. And a
/// seek may land on a recovery point that is not an IDR: its leading pictures are counted before anything is placed.
struct H264AVIDisplayOrder {
    struct Placement: Equatable {
        let token: Int
        let pts: Int64
        let dts: Int64
    }

    private struct Waiting {
        let token: Int
        let pictureOrderCount: Int64
        let codingIndex: Int
        let dts: Int64
    }

    /// Further ahead of its own slot than this is no reordering any encoder produces (x264 tops out at 16 B pictures).
    static let lookaheadCeiling = 32

    let pocStep: Int64
    let delay: Int
    let frameTicks: Int64

    /// Slots of the current coded video sequence in coding order; a picture owns the one at its display rank.
    private var slots: [Int64] = []
    private var claimed: Set<Int> = []
    private var waiting: [Waiting] = []
    private var originPOC: Int64 = 0
    /// Pictures of this sequence shown before its first one. nil while a landing on a non-IDR keyframe still counts them.
    private var leading: Int? = 0
    private var leadingSeen = 0
    /// The last `delay` slots across sequences: the decode time of a picture is the slot `delay` pictures before its own.
    private var recent: [Int64] = []
    private(set) var repaired = 0
    private(set) var unplaced = 0

    init(pocStep: Int64, delay: Int, frameTicks: Int64) {
        self.pocStep = max(1, pocStep)
        self.delay = max(0, delay)
        self.frameTicks = max(1, frameTicks)
    }

    /// Takes one picture in and returns every picture whose slot is known now. `pictureOrderCount` nil: unreadable, the
    /// picture keeps its own slot.
    mutating func admit(token: Int, slot: Int64, pictureOrderCount: Int64?) -> [Placement] {
        var placed: [Placement] = []
        if let poc = pictureOrderCount {
            // Only the start of a coded video sequence (an IDR, or a picture that resets the order) has order 0.
            if poc == 0 {
                placed = closeSequence()
                leading = 0
                originPOC = 0
            } else if slots.isEmpty {
                leading = nil
                leadingSeen = 0
                originPOC = poc
            }
        }
        let dts = decodeTime(slot)
        let index = slots.count
        slots.append(slot)
        guard let poc = pictureOrderCount else {
            claimed.insert(index)
            unplaced += 1
            placed.append(Placement(token: token, pts: slot, dts: dts))
            return placed
        }
        waiting.append(Waiting(token: token, pictureOrderCount: poc, codingIndex: index, dts: dts))
        if leading == nil {
            if poc < originPOC { leadingSeen += 1 }
            if poc > originPOC { leading = leadingSeen }
        }
        placed += settle()
        return placed
    }

    /// The stream or the sequence ended: what still waits gets the slots nobody owns, in display order.
    mutating func closeSequence() -> [Placement] {
        if leading == nil { leading = leadingSeen }
        var placed = settle()
        var free = slots.indices.filter { !claimed.contains($0) }[...]
        for entry in waiting.sorted(by: { $0.pictureOrderCount < $1.pictureOrderCount }) {
            let index = free.popFirst() ?? entry.codingIndex
            placed.append(Placement(token: entry.token, pts: max(slots[index], entry.dts), dts: entry.dts))
        }
        waiting.removeAll(keepingCapacity: true)
        slots.removeAll(keepingCapacity: true)
        claimed.removeAll(keepingCapacity: true)
        return placed
    }

    mutating func noteSeek() {
        waiting.removeAll(keepingCapacity: true)
        slots.removeAll(keepingCapacity: true)
        claimed.removeAll(keepingCapacity: true)
        recent.removeAll(keepingCapacity: true)
        leading = 0
    }

    private mutating func decodeTime(_ slot: Int64) -> Int64 {
        guard delay > 0 else { return slot }
        defer { recent.append(slot) }
        if recent.count >= delay { return recent.removeFirst() }
        return (recent.first ?? slot) - Int64(delay - recent.count) * frameTicks
    }

    private mutating func settle() -> [Placement] {
        guard let leading else { return [] }
        var placed: [Placement] = []
        var still: [Waiting] = []
        for entry in waiting {
            let distance = entry.pictureOrderCount - originPOC
            let rank = Int(distance / pocStep) + leading
            let usable = distance % pocStep == 0 && rank >= 0
                && entry.codingIndex - rank <= delay
                && rank - entry.codingIndex <= Self.lookaheadCeiling
                && !claimed.contains(rank)
            if usable, rank >= slots.count {
                still.append(entry)
                continue
            }
            let index = usable ? rank : entry.codingIndex
            if usable { repaired += 1 } else { unplaced += 1 }
            claimed.insert(index)
            placed.append(Placement(token: entry.token, pts: slots[index], dts: entry.dts))
        }
        waiting = still
        return placed
    }

    /// What the first pictures say about the stream: how far the order count moves per picture, and by how many pictures
    /// it reorders (never less than the bitstream declares). nil: field pictures or no usable order, the stream stays as it is.
    static func measure(pictureOrderCounts: [Int64?], declaredDelay: Int) -> (pocStep: Int64, delay: Int)? {
        let known = pictureOrderCounts.compactMap { $0 }
        guard known.count >= 2, let first = known.first else { return nil }
        var step: Int64 = 0
        var delay = declaredDelay
        var sequence: [Int64] = []
        for (index, poc) in known.enumerated() {
            if poc == 0, index > 0 { sequence.removeAll() }
            let origin = sequence.first ?? poc
            step = H264CompositionOffsetRepair.greatestCommonDivisor(step, abs(poc - origin))
            // Pictures decoded before this one but shown after it.
            delay = max(delay, sequence.filter { $0 > poc }.count)
            sequence.append(poc)
        }
        guard step > 0, delay <= 16, first >= 0 else { return nil }
        return (step, delay)
    }
}

/// Puts `H264AVIDisplayOrder` between the demuxer and its readers. Every packet is held, not just video, so the
/// container's interleaving survives; a picture coded ahead of its slot waits for the packet that carries that slot.
final class H264AVIDisplayOrderSession: H264TimestampRepairSession {
    enum Phase: Equatable { case sampling, ordering, off }

    private struct Entry {
        let packet: UnsafeMutablePointer<AVPacket>
        let token: Int
        var placed: Bool
    }

    private struct Sample {
        let token: Int
        let slot: Int64
        let pictureOrderCount: Int64?
    }

    private(set) var phase: Phase = .sampling
    private let streamIndex: Int32
    private let declaredDelay: Int
    private let frameTicks: Int64
    private let reader: H264PictureOrderReader
    private var order: H264AVIDisplayOrder?
    private var samples: [Sample] = []
    private var pending: [Entry] = []
    private var ready: [UnsafeMutablePointer<AVPacket>] = []
    private var pendingBytes = 0
    private var nextToken = 0
    private var lastSlot: Int64?
    private var sawFieldPicture = false
    private let lengthPrefixed: Bool

    /// nil for everything but H.264 in AVI: no other stream gets a parser or a held packet.
    init?(containerFormatName: String?, stream: UnsafeMutablePointer<AVStream>, streamIndex: Int32) {
        guard let containerFormatName, VFWDecodeOrderPTSRepair.isAVI(containerFormatName),
              let codecpar = stream.pointee.codecpar,
              codecpar.pointee.codec_id == AV_CODEC_ID_H264,
              let reader = H264PictureOrderReader(codecParameters: codecpar, timeBase: stream.pointee.time_base)
        else { return nil }
        self.streamIndex = streamIndex
        self.declaredDelay = Int(max(0, codecpar.pointee.video_delay))
        self.reader = reader
        lengthPrefixed = codecpar.pointee.extradata_size > 0 && codecpar.pointee.extradata?.pointee == 1
        let rate = stream.pointee.avg_frame_rate.num > 0 && stream.pointee.avg_frame_rate.den > 0
            ? stream.pointee.avg_frame_rate : stream.pointee.r_frame_rate
        let numerator = Double(stream.pointee.time_base.den) * Double(rate.den)
        let denominator = Double(stream.pointee.time_base.num) * Double(rate.num)
        frameTicks = denominator > 0 && numerator > 0 ? max(1, Int64((numerator / denominator).rounded())) : 1
    }

    deinit { releasePending() }

    var isDecided: Bool { phase != .sampling }
    /// AVI's index holds the slots; a keyframe is decoded `delay` slots before its own. The plan built from the index has
    /// to stand on that axis, as it does for MP4: otherwise no keyframe met its boundary once playback started inside the
    /// film, and every later segment opened 2 s late.
    var decodeTimestampOffset: Int64? {
        guard phase == .ordering, let order else { return nil }
        return -Int64(order.delay) * frameTicks
    }
    /// Where the file skips slots the decode time lies further back, by the slots skipped.
    var keyframeAdvanceTicks: Int64 {
        guard phase == .ordering, let order else { return 0 }
        return Int64(order.delay + 2) * frameTicks
    }

    func ingest(_ packet: UnsafeMutablePointer<AVPacket>) -> Bool {
        guard phase != .off else { return false }
        guard packet.pointee.stream_index == streamIndex else {
            append(packet, placed: true)
            drain()
            return true
        }
        // A writer that cannot delay its output leaves a placeholder without a picture in the slot it owes. The slot is
        // made up by the picture that came early (below) or was never needed; the bytes are nothing a decoder can use.
        guard Self.carriesSlice(bytes(of: packet)) else {
            var owned: UnsafeMutablePointer<AVPacket>? = packet
            trackedPacketFree(&owned)
            return true
        }
        // Split before anything reads the order: the parser answers for one picture per call.
        let second = splitSecondPicture(off: packet)
        take(packet, pictureOrderCount: pictureOrder(of: packet))
        if let second { take(second, pictureOrderCount: pictureOrder(of: second)) }
        if phase == .sampling {
            if samples.count >= H264CompositionOffsetRepair.sampleTarget
                || pendingBytes >= H264CompositionOffsetRepair.sampleByteBudget { decide() }
        } else {
            drain()
        }
        return true
    }

    private func take(_ packet: UnsafeMutablePointer<AVPacket>, pictureOrderCount: Int64?) {
        let token = append(packet, placed: false)
        let slot = slot(of: packet)
        if phase == .sampling {
            samples.append(Sample(token: token, slot: slot, pictureOrderCount: pictureOrderCount))
        } else {
            admit(token: token, slot: slot, pictureOrderCount: pictureOrderCount)
        }
    }

    /// A "packed" chunk holds a picture and the B picture shown before it, because the writer had one chunk per picture and
    /// no way to delay. The muxer and the decoder take one picture per packet, so the second leaves as a packet of its own.
    private func splitSecondPicture(off packet: UnsafeMutablePointer<AVPacket>) -> UnsafeMutablePointer<AVPacket>? {
        guard !lengthPrefixed, let at = Self.secondPicture(in: bytes(of: packet)), let data = packet.pointee.data else { return nil }
        let size = Int(packet.pointee.size) - at
        guard let second = trackedPacketAlloc() else { return nil }
        guard av_new_packet(second, Int32(size)) >= 0 else {
            var owned: UnsafeMutablePointer<AVPacket>? = second
            trackedPacketFree(&owned)
            return nil
        }
        memcpy(second.pointee.data, data + at, size)
        second.pointee.stream_index = packet.pointee.stream_index
        second.pointee.pos = packet.pointee.pos
        second.pointee.duration = packet.pointee.duration
        av_shrink_packet(packet, Int32(at))
        return second
    }

    private func bytes(of packet: UnsafeMutablePointer<AVPacket>) -> UnsafeBufferPointer<UInt8> {
        UnsafeBufferPointer(start: packet.pointee.data, count: packet.pointee.data == nil ? 0 : Int(max(0, packet.pointee.size)))
    }

    /// Where the second coded picture of an Annex B chunk starts, with the parameter sets that precede it; nil when there is
    /// one. A picture starts at the slice that begins with macroblock 0.
    static func secondPicture(in bytes: UnsafeBufferPointer<UInt8>) -> Int? {
        var pictures = 0
        var lead: Int?
        var index = 0
        while index + 4 < bytes.count {
            if bytes[index + 2] > 1 { index += 3; continue }
            guard bytes[index] == 0, bytes[index + 1] == 0, bytes[index + 2] == 1 else { index += 1; continue }
            let start = index > 0 && bytes[index - 1] == 0 ? index - 1 : index
            switch bytes[index + 3] & 0x1F {
            case 1, 2, 5:
                if bytes[index + 4] & 0x80 != 0 {  // first_mb_in_slice == 0
                    pictures += 1
                    if pictures == 2 { return lead ?? start }
                }
                lead = nil
            case 6...9:
                if pictures == 1, lead == nil { lead = start }
            default:
                break
            }
            index += 4
        }
        return nil
    }

    func dequeue() -> UnsafeMutablePointer<AVPacket>? { ready.isEmpty ? nil : ready.removeFirst() }

    func enqueueFront(_ packet: UnsafeMutablePointer<AVPacket>) { ready.insert(packet, at: 0) }

    func endOfStream() {
        if phase == .sampling { decide() }
        if let rest = order?.closeSequence() { apply(rest) }
        ready.append(contentsOf: pending.map(\.packet))
        pending.removeAll(keepingCapacity: true)
        pendingBytes = 0
    }

    func noteSeek() {
        // What is held belongs to the position that was left.
        releasePending()
        reader.reset()
        samples.removeAll(keepingCapacity: true)
        lastSlot = nil
        order?.noteSeek()
    }

    /// The frame index the container states; a second picture out of one chunk has none and takes the next.
    private func slot(of packet: UnsafeMutablePointer<AVPacket>) -> Int64 {
        var slot = packet.pointee.dts
        if let last = lastSlot, slot == Int64.min || slot <= last { slot = last + frameTicks }
        if slot == Int64.min { slot = 0 }
        lastSlot = slot
        return slot
    }

    private func pictureOrder(of packet: UnsafeMutablePointer<AVPacket>) -> Int64? {
        guard let poc = reader.pictureOrderCount(for: packet), poc >= 0, poc < Int64(Int32.max) else { return nil }
        guard reader.isFramePicture else { sawFieldPicture = true; return nil }
        return poc
    }

    /// Whether a short packet holds a coded slice at all. A long one always does; only placeholders are this small.
    static func carriesSlice(_ bytes: UnsafeBufferPointer<UInt8>) -> Bool {
        guard bytes.count <= 64 else { return true }
        let isSlice: (UInt8) -> Bool = { (1...5).contains($0 & 0x1F) }
        var index = 0
        while index + 3 < bytes.count {
            if bytes[index] == 0, bytes[index + 1] == 0, bytes[index + 2] == 1, isSlice(bytes[index + 3]) { return true }
            index += 1
        }
        // Length-prefixed (avcC) payloads have no start code.
        return bytes.count > 4 && bytes[0] == 0 && bytes[1] == 0 && bytes[2] == 0
            && Int(bytes[3]) <= bytes.count - 4 && bytes[3] > 1 && isSlice(bytes[4])
    }

    @discardableResult
    private func append(_ packet: UnsafeMutablePointer<AVPacket>, placed: Bool) -> Int {
        nextToken += 1
        pending.append(Entry(packet: packet, token: nextToken, placed: placed))
        pendingBytes += Int(max(0, packet.pointee.size))
        return nextToken
    }

    private func decide() {
        let sampled = samples
        samples.removeAll(keepingCapacity: false)
        guard !sawFieldPicture,
              let found = H264AVIDisplayOrder.measure(
                pictureOrderCounts: sampled.map(\.pictureOrderCount), declaredDelay: declaredDelay),
              found.delay > 0 else {
            // Nothing is reordered (coding order is display order), or the order cannot be read.
            phase = .off
            EngineLog.emit("[Demuxer] H.264 in AVI on stream \(streamIndex): times left as they are "
                           + "(delay=\(declaredDelay) fields=\(sawFieldPicture) samples=\(sampled.count))", category: .demux)
            ready.append(contentsOf: pending.map(\.packet))
            pending.removeAll(keepingCapacity: true)
            pendingBytes = 0
            return
        }
        phase = .ordering
        order = H264AVIDisplayOrder(pocStep: found.pocStep, delay: found.delay, frameTicks: frameTicks)
        EngineLog.emit("[Demuxer] H.264 in AVI on stream \(streamIndex): display order from the bitstream "
                       + "(pocStep=\(found.pocStep) delay=\(found.delay))", category: .demux)
        for sample in sampled {
            admit(token: sample.token, slot: sample.slot, pictureOrderCount: sample.pictureOrderCount)
        }
        drain()
    }

    private func admit(token: Int, slot: Int64, pictureOrderCount: Int64?) {
        if let placed = order?.admit(token: token, slot: slot, pictureOrderCount: pictureOrderCount) { apply(placed) }
    }

    private func apply(_ placements: [H264AVIDisplayOrder.Placement]) {
        for placement in placements {
            guard let index = pending.firstIndex(where: { $0.token == placement.token }) else { continue }
            pending[index].packet.pointee.pts = placement.pts
            pending[index].packet.pointee.dts = placement.dts
            pending[index].placed = true
        }
    }

    private func drain() {
        guard phase == .ordering else { return }
        let count = pending.firstIndex { !$0.placed } ?? pending.count
        guard count > 0 else { return }
        for entry in pending[..<count] {
            ready.append(entry.packet)
            pendingBytes -= Int(max(0, entry.packet.pointee.size))
        }
        pending.removeFirst(count)
    }

    private func releasePending() {
        for packet in pending.map(\.packet) + ready {
            var owned: UnsafeMutablePointer<AVPacket>? = packet
            trackedPacketFree(&owned)
        }
        pending.removeAll(keepingCapacity: true)
        ready.removeAll(keepingCapacity: true)
        pendingBytes = 0
    }
}
