package com.example.vibeemua.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

private val Dark = darkColorScheme(
    primary = Sky, onPrimary = Color(0xFF042735),
    primaryContainer = Color(0xFF173D4C), onPrimaryContainer = Color(0xFFB2F1FF),
    secondary = Sunset, onSecondary = Color(0xFF4E0E26),
    secondaryContainer = Color(0xFF4F283E), onSecondaryContainer = Color(0xFFFFDAE1),
    tertiary = Color(0xFFFFBD90), onTertiary = Color(0xFF4B270F),
    background = Color(0xFF101623), onBackground = Paper,
    surface = Shell, onSurface = Paper, surfaceTint = Color.Transparent,
    surfaceContainer = Color(0xFF1C2539), surfaceContainerLow = Color(0xFF182235),
    surfaceContainerHigh = Color(0xFF232F46), surfaceContainerHighest = Color(0xFF2B3851),
    surfaceVariant = Color(0xFF27334A), onSurfaceVariant = Color(0xFFB7C4D9),
    outline = Color(0xFF899AB7), outlineVariant = Color(0xFF334057),
    inverseSurface = Paper, inverseOnSurface = Ink,
)

private val Light = lightColorScheme(
    primary = Color(0xFF006881), onPrimary = Color.White,
    primaryContainer = Color(0xFFD0F3FA), onPrimaryContainer = Color(0xFF004E61),
    secondary = Color(0xFFB22451), onSecondary = Color.White,
    secondaryContainer = Color(0xFFFFDBE6), onSecondaryContainer = Color(0xFF801538),
    tertiary = Color(0xFF834419), onTertiary = Color.White,
    background = Paper, onBackground = Ink,
    surface = Color.White, onSurface = Ink, surfaceTint = Color.Transparent,
    surfaceContainer = Color.White, surfaceContainerLow = Color(0xFFF8FAFE),
    surfaceContainerHigh = Color(0xFFE7EDF6), surfaceContainerHighest = Color(0xFFDFE8F4),
    surfaceVariant = Color(0xFFE1E9F4), onSurfaceVariant = Color(0xFF485871),
    outline = Color(0xFF718198), outlineVariant = Color(0xFFD5DFEC),
    inverseSurface = Ink, inverseOnSurface = Paper,
)

@Composable
fun VibeEmuATheme(darkTheme: Boolean = isSystemInDarkTheme(), content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = if (darkTheme) Dark else Light, typography = Typography, content = content)
}
