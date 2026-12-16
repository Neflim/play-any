package com.neflim.playany.ui.theme

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toArgb
import com.neflim.playany.model.AndroidPalette

@Immutable
data class PlayAnyColors(
    val bgRoot: Color,
    val bgPanel: Color,
    val bgElevated: Color,
    val accent: Color,
    val onAccent: Color,
    val accentDim: Color,
    val textPrimary: Color,
    val textSecondary: Color,
    val textMuted: Color,
    val borderSubtle: Color,
    val vinylArcEnd: Color,
    val ambient: Color,
    val gold: Color = Color(0xFFF5B942),
    val danger: Color = Color(0xFFF43F5E),
)

val LocalPlayAnyColors = staticCompositionLocalOf {
    paletteColorsFor(AndroidPalette.EMERALD, Color(0xFF1ED760))
}

fun paletteColorsFor(palette: AndroidPalette, adaptiveSeed: Color): PlayAnyColors {
    return when (palette) {
        AndroidPalette.EMERALD -> PlayAnyColors(
            bgRoot = Color(0xFF000000),
            bgPanel = Color(0xFF121214),
            bgElevated = Color(0xFF1B1B20),
            accent = Color(0xFF1ED760),
            onAccent = Color(0xFF04150A),
            accentDim = Color(0x281ED760),
            textPrimary = Color(0xFFF5F5F7),
            textSecondary = Color(0xFFA1A1AA),
            textMuted = Color(0xFF71717A),
            borderSubtle = Color(0x18FFFFFF),
            vinylArcEnd = Color(0xFF86EFAC),
            ambient = adaptiveSeed,
        )
        AndroidPalette.AMBER_VINYL -> PlayAnyColors(
            bgRoot = Color(0xFF0A0806),
            bgPanel = Color(0xFF15110C),
            bgElevated = Color(0xFF201912),
            accent = Color(0xFFF59E0B),
            onAccent = Color(0xFF1A1104),
            accentDim = Color(0x2CF59E0B),
            textPrimary = Color(0xFFF7F3EC),
            textSecondary = Color(0xFFB5A896),
            textMuted = Color(0xFF7C7060),
            borderSubtle = Color(0x22F5BE5A),
            vinylArcEnd = Color(0xFFFDE047),
            ambient = adaptiveSeed,
        )
        AndroidPalette.CRIMSON -> PlayAnyColors(
            bgRoot = Color(0xFF0A0B10),
            bgPanel = Color(0xFF171924),
            bgElevated = Color(0xFF222536),
            accent = Color(0xFFFA2D48),
            onAccent = Color(0xFFFFFFFF),
            accentDim = Color(0x2CFA2D48),
            textPrimary = Color(0xFFF5F5F7),
            textSecondary = Color(0xFFA8AAB8),
            textMuted = Color(0xFF707386),
            borderSubtle = Color(0x22FFFFFF),
            vinylArcEnd = Color(0xFFFDA4AF),
            ambient = adaptiveSeed,
        )
        AndroidPalette.OLED_CYAN -> PlayAnyColors(
            bgRoot = Color(0xFF000000),
            bgPanel = Color(0xFF06070A),
            bgElevated = Color(0xFF10131C),
            accent = Color(0xFF00E5FF),
            onAccent = Color(0xFF020B12),
            accentDim = Color(0x2600E5FF),
            textPrimary = Color(0xFFF5F7FA),
            textSecondary = Color(0xFF9AA4B2),
            textMuted = Color(0xFF667080),
            borderSubtle = Color(0x2600E5FF),
            vinylArcEnd = Color(0xFF93C5FD),
            ambient = adaptiveSeed,
        )
        AndroidPalette.VIOLET_NEON -> PlayAnyColors(
            bgRoot = Color(0xFF07050C),
            bgPanel = Color(0xFF130E1F),
            bgElevated = Color(0xFF1E1730),
            accent = Color(0xFFA855F7),
            onAccent = Color(0xFFFFFFFF),
            accentDim = Color(0x30A855F7),
            textPrimary = Color(0xFFF6F3FF),
            textSecondary = Color(0xFFAEA3C4),
            textMuted = Color(0xFF766A91),
            borderSubtle = Color(0x26A855F7),
            vinylArcEnd = Color(0xFFF0ABFC),
            ambient = adaptiveSeed,
        )
        AndroidPalette.ROSE_GOLD -> PlayAnyColors(
            bgRoot = Color(0xFF0B070A),
            bgPanel = Color(0xFF171016),
            bgElevated = Color(0xFF241822),
            accent = Color(0xFFF472B6),
            onAccent = Color(0xFF1C0712),
            accentDim = Color(0x2CF472B6),
            textPrimary = Color(0xFFFAF3F7),
            textSecondary = Color(0xFFB89FAD),
            textMuted = Color(0xFF806A76),
            borderSubtle = Color(0x24F472B6),
            vinylArcEnd = Color(0xFFFDE68A),
            ambient = adaptiveSeed,
        )
        AndroidPalette.OCEAN_BLUE -> PlayAnyColors(
            bgRoot = Color(0xFF060B12),
            bgPanel = Color(0xFF0E1724),
            bgElevated = Color(0xFF172538),
            accent = Color(0xFF38BDF8),
            onAccent = Color(0xFF04131D),
            accentDim = Color(0x2C38BDF8),
            textPrimary = Color(0xFFF2F7FC),
            textSecondary = Color(0xFF9BB0C6),
            textMuted = Color(0xFF657990),
            borderSubtle = Color(0x2438BDF8),
            vinylArcEnd = Color(0xFFA5F3FC),
            ambient = adaptiveSeed,
        )
        AndroidPalette.ADAPTIVE -> {
            val hsv = FloatArray(3)
            android.graphics.Color.colorToHSV(adaptiveSeed.toArgb(), hsv)
            val darkRoot = Color(android.graphics.Color.HSVToColor(floatArrayOf(hsv[0], (hsv[1] * 0.45f).coerceAtMost(0.32f), 0.05f)))
            val darkPanel = Color(android.graphics.Color.HSVToColor(floatArrayOf(hsv[0], (hsv[1] * 0.42f).coerceAtMost(0.30f), 0.10f)))
            val darkElev = Color(android.graphics.Color.HSVToColor(floatArrayOf(hsv[0], (hsv[1] * 0.40f).coerceAtMost(0.28f), 0.15f)))
            val arcEnd = Color(android.graphics.Color.HSVToColor(floatArrayOf((hsv[0] + 28f) % 360f, (hsv[1] * 0.9f).coerceAtMost(0.85f), 0.92f)))
            val onAcc = if (adaptiveSeed.luminance() > 0.42f) Color(0xFF070A09) else Color(0xFFFFFFFF)
            PlayAnyColors(
                bgRoot = darkRoot,
                bgPanel = darkPanel,
                bgElevated = darkElev,
                accent = adaptiveSeed,
                onAccent = onAcc,
                accentDim = adaptiveSeed.copy(alpha = 0.19f),
                textPrimary = Color(0xFFF5F5F7),
                textSecondary = Color(0xFFB4B4BD),
                textMuted = Color(0xFF7B7B86),
                borderSubtle = adaptiveSeed.copy(alpha = 0.20f),
                vinylArcEnd = arcEnd,
                ambient = adaptiveSeed,
            )
        }
    }
}

@Composable
fun PlayAnyTheme(
    palette: AndroidPalette,
    adaptiveColorArgb: Long,
    content: @Composable () -> Unit,
) {
    val target = paletteColorsFor(palette, Color(adaptiveColorArgb))
    val animSpec = tween<Color>(durationMillis = 360)

    val bgRoot by animateColorAsState(target.bgRoot, animSpec, label = "bgRoot")
    val bgPanel by animateColorAsState(target.bgPanel, animSpec, label = "bgPanel")
    val bgElevated by animateColorAsState(target.bgElevated, animSpec, label = "bgElev")
    val accent by animateColorAsState(target.accent, animSpec, label = "accent")
    val onAccent by animateColorAsState(target.onAccent, animSpec, label = "onAccent")
    val ambient by animateColorAsState(target.ambient, animSpec, label = "ambient")

    val animated = target.copy(
        bgRoot = bgRoot,
        bgPanel = bgPanel,
        bgElevated = bgElevated,
        accent = accent,
        onAccent = onAccent,
        accentDim = accent.copy(alpha = 0.18f),
        ambient = ambient,
    )

    val m3Scheme = darkColorScheme(
        primary = animated.accent,
        onPrimary = animated.onAccent,
        background = animated.bgRoot,
        onBackground = animated.textPrimary,
        surface = animated.bgPanel,
        onSurface = animated.textPrimary,
        surfaceVariant = animated.bgElevated,
        onSurfaceVariant = animated.textSecondary,
        outline = animated.borderSubtle,
    )

    CompositionLocalProvider(LocalPlayAnyColors provides animated) {
        MaterialTheme(
            colorScheme = m3Scheme,
            content = content,
        )
    }
}
