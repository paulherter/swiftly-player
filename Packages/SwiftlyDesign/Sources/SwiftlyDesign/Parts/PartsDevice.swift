import SwiftUI

/// Which kind of device a part draws for. The parts of one family share one design; the device only changes sizes, the
/// pointer's hover, the remote's focus and the touch reach. The default is the device the code runs on.
public enum SwiftlyDevice: Sendable, CaseIterable {
    case phone, pad, mac, tv

    public static var current: SwiftlyDevice {
        #if os(tvOS)
        .tv
        #elseif os(macOS)
        .mac
        #elseif canImport(UIKit)
        UIDevice.current.userInterfaceIdiom.padLike ? .pad : .phone
        #else
        .phone
        #endif
    }

    /// A finger (phone, pad) reaches 44 pt; a pointer or a remote does not need the reach.
    public var isTouch: Bool { self == .phone || self == .pad }
}

#if os(iOS)
public extension UIUserInterfaceIdiom {
    /// The big-screen layout: an iPad, and the iPad app on a Mac (Mac Catalyst at full size reports `.mac`, not `.pad`).
    var padLike: Bool { self == .pad || self == .mac }
}
#endif
