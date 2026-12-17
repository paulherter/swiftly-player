import CoreGraphics

/// **Measures a page part owns**, named for that part (same values as the general tokens they come from). A page that
/// needs one of them asks its part here instead of borrowing another part's role token (`lint-components` role-token).
public enum SwiftlyPartSpacing {
    /// "Wer schaut?" cover: room above and below the people.
    public enum WhoWatches {
        public static let coverGap = SwiftlyTokens.Spacing.headerTop
    }
    /// The series page: room under its header.
    public enum Series {
        public static let headerBottom = SwiftlyTokens.Spacing.headerTop
    }
    /// An episode row: its own top and bottom padding.
    public enum Episodes {
        public static let rowPadV = SwiftlyTokens.Spacing.rowPadV
    }
}
