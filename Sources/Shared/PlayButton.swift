import SwiftUI

/// The mark's play shape on its own, cropped to its bounds (from the emblem's path).
struct PlayTriangle: View {
    var width: CGFloat = 10
    var height: CGFloat = 11

    var body: some View {
        SVGForm(data: Mark.emblemForm, box: CGRect(x: 322, y: 270, width: 433, height: 474))
            .frame(width: width, height: height)
            .accessibilityHidden(true)
    }
}
