package com.example.vibeemua

import android.graphics.BitmapFactory
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.*
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.example.vibeemua.ui.theme.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.text.DateFormat
import java.util.Date

internal fun playedAt(time: Long?): String = if (time == null) "Never" else
    DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(time))

@Composable
internal fun GameArt(game: GameInstance?, repository: GameInstancesRepository, modifier: Modifier = Modifier) {
    val image by produceState<Pair<ImageBitmap, FilterQuality>?>(null, game?.id, game?.lastPlayedMillis, game?.romDisplayName) {
        value = withContext(Dispatchers.IO) {
            val id = game?.id ?: return@withContext null
            fun picture(file: java.io.File, quality: FilterQuality) = if (!file.isFile) null else
                BitmapFactory.decodeFile(file.absolutePath)?.let { it.asImageBitmap() to quality }
            picture(repository.boxArt(id), FilterQuality.Medium) ?: picture(repository.previewFile(id), FilterQuality.None)
        }
    }
    Box(modifier.aspectRatio(160f / 144f).clip(RoundedCornerShape(9.dp)).background(Bezel),
        contentAlignment = Alignment.Center) {
        val picture = image
        if (picture != null) {
            val (frame, quality) = picture
            Image(frame, null, Modifier.fillMaxSize(), contentScale = ContentScale.Fit, filterQuality = quality)
        } else if (game == null || game.demo) {
            Image(painterResource(R.drawable.cloudrise), null, Modifier.fillMaxSize(), contentScale = ContentScale.Fit)
        } else {
            Text(game.nickname.take(2).uppercase(), style = MaterialTheme.typography.titleLarge, color = Sky)
        }
    }
}

@Composable
internal fun FeaturedGame(
    game: GameInstance?,
    repository: GameInstancesRepository,
    play: () -> Unit,
    details: (() -> Unit)? = null,
    resume: Boolean = false,
) {
    val demo = game == null
    val name = game?.nickname ?: "Cloudrise"
    val label = when {
        demo -> "Play demo"
        resume -> "Resume"
        else -> "Play"
    }
    Surface(Modifier.fillMaxWidth(), shape = panelShape, color = Shell, contentColor = Paper) {
        BoxWithConstraints(Modifier.background(Brush.linearGradient(
            listOf(Color(0xFF1C374A), Shell, Color(0xFF37273F))))) {
            val art = (maxWidth * .36f).coerceIn(84.dp, 212.dp)
            Column(Modifier.padding(18.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                GameHeading(art, image = {
                    GameArt(game, repository, Modifier.width(art).clickable(role = Role.Button,
                        onClickLabel = label, onClick = play))
                }) {
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(if (demo) "DEMO ROM" else "LAST PLAYED", color = Sky,
                            style = MaterialTheme.typography.labelSmall)
                        Text(name, Modifier.clickable(role = Role.Button, onClickLabel = label, onClick = play),
                            maxLines = 3, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.headlineSmall)
                        Text(if (demo) "Press Start for Air Mail." else playedAt(game.lastPlayedMillis),
                            style = MaterialTheme.typography.bodyMedium, color = Color(0xFFC8D4E5))
                    }
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    Button(play, Modifier.weight(1f).heightIn(min = 48.dp), shape = itemShape,
                        colors = ButtonDefaults.buttonColors(containerColor = Sky, contentColor = Bezel)) {
                        Icon(Icons.Default.PlayArrow, null)
                        Spacer(Modifier.width(6.dp))
                        Text(label)
                    }
                    if (details != null) {
                        ToolButton(Icons.Default.MoreVert, "Details for $name", details)
                    }
                }
            }
        }
    }
}

@Composable
internal fun LibraryRow(
    game: GameInstance,
    repository: GameInstancesRepository,
    play: () -> Unit,
    favorite: () -> Unit,
    details: () -> Unit,
    resume: Boolean = false,
) {
    Panel {
        PlaythroughRow(game, repository, if (resume) "Resume · ${game.romDisplayName}" else game.romDisplayName,
            play, resume = resume) {
            FavoriteButton(game, favorite)
            ToolButton(Icons.Default.MoreVert, "Details for ${game.nickname}", details)
        }
    }
}

@Composable
internal fun PlaythroughRow(
    game: GameInstance, repository: GameInstancesRepository, detail: String, play: () -> Unit,
    detailLines: Int = 1, resume: Boolean = false, actions: @Composable RowScope.() -> Unit = {},
) {
    Row(Modifier.fillMaxWidth().clickable(role = Role.Button, onClickLabel = if (resume) "Resume" else "Play", onClick = play)
        .padding(start = 12.dp, end = 2.dp, top = 12.dp, bottom = 12.dp),
        verticalAlignment = Alignment.CenterVertically) {
        GameArt(game, repository, Modifier.width(61.dp))
        Column(Modifier.weight(1f).padding(horizontal = 12.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(game.nickname, style = MaterialTheme.typography.titleMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(detail, color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.bodyMedium, maxLines = detailLines, overflow = TextOverflow.Ellipsis)
        }
        actions()
    }
}

@Composable
internal fun FavoriteButton(game: GameInstance, favorite: () -> Unit) {
    FavoriteButton(game.favorite, if (game.favorite) "Remove from favorites" else "Add to favorites",
        enabled = true, toggle = favorite)
}
