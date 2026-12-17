import SwiftUI

/// **The scale a whole app is drawn at** (the Mac's "scaled iPad" look, `MacScale` in the app). SwiftUI reports a view's
/// `.global` frame in the scaled picture's coordinates (what is on screen), while a position or an offset is applied in the
/// view's own unscaled layout space. Whoever turns a global frame into a position inside the scaled picture divides it by this
/// (1 when nothing is scaled).
private struct SwiftlyGlobalScaleKey: EnvironmentKey { static let defaultValue: CGFloat = 1 }

public extension EnvironmentValues {
    var swiftlyGlobalScale: CGFloat {
        get { self[SwiftlyGlobalScaleKey.self] }
        set { self[SwiftlyGlobalScaleKey.self] = newValue }
    }
}

public extension CGRect {
    /// A `.global` frame as layout coordinates of a picture drawn at `scale` from the window's top left.
    func unscaled(by scale: CGFloat) -> CGRect {
        scale == 1 || scale <= 0 ? self : CGRect(x: minX / scale, y: minY / scale, width: width / scale, height: height / scale)
    }
}
