package com.aykutcincik.mimir.ui.theme

import androidx.compose.material3.Typography
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

private fun heading(size: Int, line: Int) = TextStyle(
    fontFamily = FontFamily.Serif,
    fontWeight = FontWeight.SemiBold,
    fontSize = size.sp,
    lineHeight = line.sp,
)

private fun text(size: Int, line: Int, weight: FontWeight = FontWeight.Normal) = TextStyle(
    fontFamily = FontFamily.SansSerif,
    fontWeight = weight,
    fontSize = size.sp,
    lineHeight = line.sp,
)

// Altı boy yeter: 34, 22, 18 serif başlık; 15, 13, 12 sistem yazısı.
val MimirTypography = Typography(
    displayLarge = heading(34, 42),
    displayMedium = heading(34, 42),
    displaySmall = heading(34, 42),
    headlineLarge = heading(22, 28),
    headlineMedium = heading(22, 28),
    headlineSmall = heading(22, 28),
    titleLarge = heading(22, 28),
    titleMedium = heading(18, 24),
    titleSmall = text(15, 20, FontWeight.SemiBold),
    bodyLarge = text(15, 22),
    bodyMedium = text(15, 22),
    bodySmall = text(13, 18),
    labelLarge = text(15, 20, FontWeight.SemiBold),
    labelMedium = text(13, 18),
    labelSmall = text(12, 16),
)
