/// **What a player on the remote does when the picture stops by itself** (the stream broke off, the system interrupted it).
///
/// Without a focused element tvOS delivers no press to the player: Menu then goes to the system and leaves the whole app. The
/// bar takes focus only while the controls are up, so sending focus there under hidden controls left it nowhere.
public enum PlayerRest {
    public enum Home: Sendable, Equatable { case offering, bar, idle }

    /// Where focus belongs. Always a place that can take it now.
    public static func home(controlsShown: Bool, cardShown: Bool) -> Home {
        if controlsShown { return .bar }
        return cardShown ? .offering : .idle
    }

    /// Whether the controls come up over a picture that stands: it must offer play and the way out.
    /// Not over the card of the next episode, during a switch or a handover, or at the end of the title: there the next
    /// episode takes over, or the core closes the player.
    public static func showsControls(running: Bool, pictureShown: Bool, menuOpen: Bool, cardShown: Bool,
                                     switching: Bool, atEnd: Bool) -> Bool {
        !running && pictureShown && !menuOpen && !cardShown && !switching && !atEnd
    }
}
