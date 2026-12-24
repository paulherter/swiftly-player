/// **What a press on the Apple TV remote means in the player**: fetch the controls, or act (seek, pause).
///
/// The controls' visibility decides, not the focus. tvOS can leave the focus on the rest layer for as long as nothing is
/// pressed although the bar is on screen; a rule that asked the focus alone then took the next press for "show the controls"
/// and it was lost.
public enum PlayerPress: Equatable, Sendable {
    case show
    case act

    /// - Parameters:
    ///   - onBar: the time bar holds the focus (otherwise the rest layer does).
    ///   - controlsShown: the controls were on screen before this press.
    ///   - openedByThisTouch: the finger that presses fetched them itself by sliding a little; its press still only shows them.
    public static func meaning(onBar: Bool, controlsShown: Bool, openedByThisTouch: Bool) -> PlayerPress {
        onBar || (controlsShown && !openedByThisTouch) ? .act : .show
    }
}
