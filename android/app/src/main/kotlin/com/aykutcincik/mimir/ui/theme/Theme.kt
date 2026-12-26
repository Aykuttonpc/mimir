package com.aykutcincik.mimir.ui.theme

import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat

private fun ColorScheme.with(p: Palette) = copy(
    primary = p.primary,
    onPrimary = p.onPrimary,
    primaryContainer = p.mine,
    onPrimaryContainer = p.text,
    inversePrimary = p.mine,
    secondary = p.accent,
    onSecondary = p.onAccent,
    secondaryContainer = p.hover,
    onSecondaryContainer = p.text,
    tertiary = p.ok,
    onTertiary = p.onOk,
    tertiaryContainer = p.warnBg,
    onTertiaryContainer = p.warnText,
    background = p.bg,
    onBackground = p.text,
    surface = p.panel,
    onSurface = p.text,
    surfaceVariant = p.raised,
    onSurfaceVariant = p.quiet,
    // Yükseklik tonu mavi karıştırmasın; yüzeyler paletteki renkte kalsın.
    surfaceTint = p.panel,
    inverseSurface = p.text,
    inverseOnSurface = p.bg,
    error = p.error,
    onError = p.onError,
    errorContainer = p.errorBg,
    onErrorContainer = p.text,
    outline = p.edge,
    outlineVariant = p.line,
    surfaceBright = p.hover,
    surfaceDim = p.bg,
    surfaceContainerLowest = p.bg,
    surfaceContainerLow = p.panel,
    surfaceContainer = p.raised,
    surfaceContainerHigh = p.raised,
    surfaceContainerHighest = p.hover,
)

private val LightScheme = lightColorScheme().with(LightPalette)
private val DarkScheme = darkColorScheme().with(DarkPalette)

@Composable
fun MimirTheme(
    themeMode: ThemeMode = ThemeMode.System,
    dynamicColor: Boolean = false,   // Material You — kullanıcı isteğe bağlı, default brand renkler
    content: @Composable () -> Unit,
) {
    val systemDark = isSystemInDarkTheme()
    val useDark = when (themeMode) {
        ThemeMode.System -> systemDark
        ThemeMode.Light -> false
        ThemeMode.Dark -> true
    }

    val ctx = LocalContext.current
    val colorScheme = when {
        dynamicColor && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> {
            if (useDark) dynamicDarkColorScheme(ctx) else dynamicLightColorScheme(ctx)
        }
        useDark -> DarkScheme
        else -> LightScheme
    }

    val view = LocalView.current
    if (!view.isInEditMode) {
        SideEffect {
            val window = (view.context as? android.app.Activity)?.window
            if (window != null) {
                window.statusBarColor = colorScheme.background.toArgb()
                WindowCompat.getInsetsController(window, view)
                    .isAppearanceLightStatusBars = !useDark
            }
        }
    }

    MaterialTheme(
        colorScheme = colorScheme,
        typography = MimirTypography,
        shapes = MimirShapes,
        content = content,
    )
}
