package com.example.vibeemua.ui.theme

import androidx.compose.material3.Typography
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

private fun type(size: Int, height: Int, weight: FontWeight, tracking: Float = 0f) =
    TextStyle(fontWeight = weight, fontSize = size.sp, lineHeight = height.sp, letterSpacing = tracking.sp)

internal val Typography = Typography(
    headlineMedium = type(27, 33, FontWeight.Bold, -.5f),
    headlineSmall = type(23, 30, FontWeight.Bold, -.35f),
    titleLarge = type(21, 28, FontWeight.SemiBold, -.3f),
    titleMedium = type(17, 23, FontWeight.SemiBold, -.1f),
    titleSmall = type(15, 21, FontWeight.Medium),
    bodyLarge = type(16, 23, FontWeight.Normal),
    bodyMedium = type(14, 20, FontWeight.Normal),
    bodySmall = type(12, 17, FontWeight.Normal),
    labelLarge = type(15, 20, FontWeight.SemiBold),
    labelMedium = type(13, 18, FontWeight.Medium),
    labelSmall = type(11, 16, FontWeight.SemiBold, .4f),
)
