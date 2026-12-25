package com.example.vibeemua

import android.graphics.Bitmap
import android.os.SystemClock
import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.example.vibeemua.ui.theme.Paper
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Per-cartridge, memory-only cache. Never hold a machine handle during IO. */
internal class BadgeImages(
    private val fetch: (String) -> IntArray? = NativeBridge()::achievementBadge,
) {
    private data class Entry(val image: ImageBitmap?, val loaded: Long)
    private val images = LruCache<String, Entry>(80)
    private val io = Dispatchers.IO.limitedParallelism(3)

    suspend fun load(file: String): ImageBitmap? {
        if (file.isEmpty()) return null
        return withContext(io) {
            val cached = images.get(file)
            if (cached != null && (cached.image != null || SystemClock.elapsedRealtime() - cached.loaded < 45_000)) {
                return@withContext cached.image
            }
            val pixels = fetch(file)
            val bitmap = if (pixels != null && pixels.size >= 3 && pixels[0] in 1..192 && pixels[1] in 1..192
                && pixels.size == 2 + pixels[0] * pixels[1]) {
                Bitmap.createBitmap(pixels, 2, pixels[0], pixels[0], pixels[1], Bitmap.Config.ARGB_8888).asImageBitmap()
            } else null
            images.put(file, Entry(bitmap, SystemClock.elapsedRealtime()))
            bitmap
        }
    }
}

internal val LocalBadgeImages = staticCompositionLocalOf<BadgeImages?> { null }

private val Gold = Color(0xFFFFD071)

@Composable
internal fun AchievementBadge(file: String, earned: Boolean, modifier: Modifier) {
    val cache = LocalBadgeImages.current
    key(cache, file) {
        val image by produceState<ImageBitmap?>(null) { value = cache?.load(file) }
        val shape = RoundedCornerShape(5.dp)
        Box(modifier.clip(shape).background(if (earned) Color(0xFF363128) else MaterialTheme.colorScheme.surfaceVariant),
            contentAlignment = Alignment.Center) {
            val picture = image
            if (picture != null) Image(picture, null, Modifier.fillMaxSize())
            else Icon(PlayerIcons.Trophy, null, Modifier.fillMaxSize(.6f),
                tint = if (earned) Gold else MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/** Replaces the game name or speed readout only. A Surface or Snackbar
 * would claim touches, even with no actions. */
@Composable
internal fun UnlockBanner(unlock: AchievementUnlock, modifier: Modifier) {
    BoxWithConstraints(modifier.height(42.dp).clip(RoundedCornerShape(9.dp)).background(Color(0xFF293752))
        .testTag("achievement-unlock").semantics(mergeDescendants = true) {
            liveRegion = LiveRegionMode.Polite
            contentDescription = "Unlocked ${unlock.title}, ${unlock.points} points"
        }) {
        val wide = maxWidth >= 150.dp
        val narrow = maxWidth < 94.dp
        Row(Modifier.fillMaxSize().padding(horizontal = 5.dp), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = if (narrow) Arrangement.Center else Arrangement.spacedBy(6.dp)) {
            AchievementBadge(unlock.badge, true, Modifier.size(if (wide || narrow) 32.dp else 25.dp))
            if (!narrow) Column(Modifier.weight(1f), verticalArrangement = Arrangement.Center) {
                Text(if (wide) "Unlocked · ${unlock.points} pts" else "${unlock.points} pts", color = Gold,
                    maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.labelSmall)
                Text(unlock.title, color = Paper, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    style = if (wide) MaterialTheme.typography.labelLarge else MaterialTheme.typography.labelMedium)
            }
        }
    }
}
