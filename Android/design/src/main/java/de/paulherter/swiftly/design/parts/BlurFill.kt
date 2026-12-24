// Twin of `BlurFill` (Picture.swift): the blurred stand-in of a picture, painted in the picture's final size until the sharp one
// dissolves over it. The app hands in the tiny picture the core decoded from the BlurHash; this part only scales it up softly.
package de.paulherter.swiftly.design.parts

import androidx.compose.foundation.Image
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale

@Composable
fun SwiftlyBlurFill(picture: ImageBitmap, modifier: Modifier = Modifier, alignment: Alignment = Alignment.Center) {
    Image(picture, contentDescription = null, modifier = modifier, alignment = alignment, contentScale = ContentScale.Crop, filterQuality = FilterQuality.High)
}
