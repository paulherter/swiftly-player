import AudioToolbox
import CoreMedia

/// **Interleaved `Float32` PCM as a `CMSampleBuffer`** for `AVSampleBufferAudioRenderer`: the samples at the
/// file's own rate and channel count, no conversion.
enum PcmSampleBuffer {
    enum Failure: Error { case format, buffer, sample }

    /// The format of a block. Mono and stereo carry a channel layout; more channels are discrete in order.
    static func formatDescription(sampleRate: UInt32, channels: UInt16) throws -> CMAudioFormatDescription {
        let channelCount = UInt32(max(channels, 1))
        var asbd = AudioStreamBasicDescription(
            mSampleRate: Float64(sampleRate), mFormatID: kAudioFormatLinearPCM,
            mFormatFlags: kAudioFormatFlagsNativeFloatPacked, mBytesPerPacket: 4 * channelCount,
            mFramesPerPacket: 1, mBytesPerFrame: 4 * channelCount, mChannelsPerFrame: channelCount,
            mBitsPerChannel: 32, mReserved: 0)
        var layout = AudioChannelLayout()
        switch channelCount {
        case 1: layout.mChannelLayoutTag = kAudioChannelLayoutTag_Mono
        case 2: layout.mChannelLayoutTag = kAudioChannelLayoutTag_Stereo
        default: layout.mChannelLayoutTag = kAudioChannelLayoutTag_DiscreteInOrder | channelCount
        }
        var description: CMAudioFormatDescription?
        let status = CMAudioFormatDescriptionCreate(
            allocator: kCFAllocatorDefault, asbd: &asbd, layoutSize: MemoryLayout<AudioChannelLayout>.size,
            layout: &layout, magicCookieSize: 0, magicCookie: nil, extensions: nil, formatDescriptionOut: &description)
        guard status == noErr, let description else { throw Failure.format }
        return description
    }

    /// A ready sample buffer of `frames` frames starting at `pts`. The samples are copied.
    static func make(
        samples: [Float], frames: Int, format: CMAudioFormatDescription, pts: CMTime
    ) throws -> CMSampleBuffer {
        let byteCount = samples.count * MemoryLayout<Float>.size
        guard frames > 0, byteCount > 0 else { throw Failure.buffer }
        var block: CMBlockBuffer?
        guard
            CMBlockBufferCreateWithMemoryBlock(
                allocator: kCFAllocatorDefault, memoryBlock: nil, blockLength: byteCount,
                blockAllocator: kCFAllocatorDefault, customBlockSource: nil, offsetToData: 0,
                dataLength: byteCount, flags: kCMBlockBufferAssureMemoryNowFlag, blockBufferOut: &block) == kCMBlockBufferNoErr,
            let block
        else { throw Failure.buffer }
        let copied = samples.withUnsafeBytes {
            CMBlockBufferReplaceDataBytes(
                with: $0.baseAddress!, blockBuffer: block, offsetIntoDestination: 0, dataLength: byteCount)
        }
        guard copied == kCMBlockBufferNoErr else { throw Failure.buffer }
        var buffer: CMSampleBuffer?
        let status = CMAudioSampleBufferCreateReadyWithPacketDescriptions(
            allocator: kCFAllocatorDefault, dataBuffer: block, formatDescription: format, sampleCount: frames,
            presentationTimeStamp: pts, packetDescriptions: nil, sampleBufferOut: &buffer)
        guard status == noErr, let buffer else { throw Failure.sample }
        return buffer
    }
}
