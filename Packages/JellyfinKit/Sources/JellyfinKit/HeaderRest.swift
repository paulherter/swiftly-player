import Foundation

/// **Where a page with a big title under its pinned way back may come to rest.**
///
/// The big title travels up under the back button and the small one takes over after `travel`. In between it stands half
/// behind the button, which is fine under a finger and wrong as a resting place. A short page made it permanent: with only
/// 15 pt to scroll it could never get past the button.
public enum HeaderRest {

    /// The resting offset for a scroll that would end at `target`: the title is either all there or all gone.
    public static func offset(target: Double, travel: Double) -> Double {
        guard target > 0, target < travel else { return target }
        return target < travel / 2 ? 0 : travel
    }
}
