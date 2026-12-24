// SwiftUI gradients are laid out in unit points of the shape they fill; Compose brushes take pixels. These helpers keep the
// SwiftUI form so a ported part can say "from top-leading to bottom-trailing" with the same numbers.
package de.paulherter.swiftly.design.parts

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.LinearGradientShader
import androidx.compose.ui.graphics.Shader
import androidx.compose.ui.graphics.ShaderBrush

/** A linear gradient between two unit points (0…1 of the filled size), like SwiftUI `LinearGradient(startPoint:endPoint:)`. */
class RelativeLinearGradient(private val stops: List<Pair<Float, Color>>, private val start: Offset, private val end: Offset) : ShaderBrush() {
    override fun createShader(size: Size): Shader = LinearGradientShader(
        from = Offset(start.x * size.width, start.y * size.height),
        to = Offset(end.x * size.width, end.y * size.height),
        colors = stops.map { it.second },
        colorStops = stops.map { it.first },
    )

    override fun equals(other: Any?): Boolean = other is RelativeLinearGradient && other.stops == stops && other.start == start && other.end == end
    override fun hashCode(): Int = (stops.hashCode() * 31 + start.hashCode()) * 31 + end.hashCode()
}
