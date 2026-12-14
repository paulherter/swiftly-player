import Foundation

/// Values that have no design token yet. Each one has a line in the token wish list for the
/// Design chat; once the token exists, the call site switches to it and the line here goes.
enum TokensPending {
    /// Selected row with "Increase contrast" on: white 16 percent (normal `surface.selected` is 8).
    static let surfaceSelectedContrast: UInt32 = 0xFFFFFF29
    /// Row outline with "Increase contrast" on: white 28 percent, 1 pt.
    static let borderContrast: UInt32 = 0xFFFFFF47
    static let borderContrastWidth: CGFloat = 1
}
