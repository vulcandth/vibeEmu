package com.example.vibeemua

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.ArrowDropDown
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties

internal val panelSpacing = Arrangement.spacedBy(12.dp)
internal val panelShape = RoundedCornerShape(20.dp)
internal val itemShape = RoundedCornerShape(13.dp)

/** Full-screen settings editors share the same safe area and Back behavior. */
@Composable
internal fun EditorWindow(
    close: () -> Unit,
    color: Color = MaterialTheme.colorScheme.background,
    immersive: Boolean = false,
    content: @Composable BoxScope.() -> Unit,
) {
    Dialog(onDismissRequest = close, properties = DialogProperties(
        usePlatformDefaultWidth = false, decorFitsSystemWindows = false,
    )) {
        PlayerSurface(immersive, color, content)
    }
}

/** Give the title its own line if the preview and trailing action would
 * squeeze it into a column narrower than a typical short game name. */
@Composable
internal fun GameHeading(
    imageWidth: Dp,
    image: @Composable () -> Unit,
    action: (@Composable () -> Unit)? = null,
    title: @Composable () -> Unit,
) {
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val scale = LocalDensity.current.fontScale
        val trailing = if (action == null) 0.dp else 76.dp * scale + 16.dp
        val leading = if (imageWidth == 0.dp) 0.dp else imageWidth + 16.dp
        if (maxWidth - leading - trailing < 126.dp * scale) {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween) {
                    image()
                    action?.invoke()
                }
                title()
            }
        } else {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                image()
                Box(Modifier.weight(1f)) { title() }
                action?.invoke()
            }
        }
    }
}

@Composable
internal fun AppBar(
    title: String,
    back: (() -> Unit)? = null,
    actions: @Composable RowScope.() -> Unit = {},
) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = if (back == null) 20.dp else 4.dp, end = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (back != null) ToolButton(Icons.AutoMirrored.Filled.ArrowBack, "Back", back)
        Text(title, Modifier.weight(1f).padding(horizontal = if (back == null) 0.dp else 4.dp).semantics { heading() },
            style = MaterialTheme.typography.titleLarge, maxLines = 2, overflow = TextOverflow.Ellipsis)
        actions()
    }
}

@Composable
internal fun browserLink(notify: (String) -> Unit): (String) -> Unit {
    val uri = LocalUriHandler.current
    return { url ->
        try {
            uri.openUri(url)
        } catch (_: IllegalArgumentException) {
            notify("No browser available to open $url")
        }
    }
}

/** Common width, insets and back behavior for phone, tablet and TV pages. */
@Composable
internal fun Page(
    title: String,
    back: () -> Unit,
    actions: @Composable RowScope.() -> Unit = {},
    content: @Composable ColumnScope.() -> Unit,
) {
    BackHandler(onBack = back)
    Column(Modifier.widthIn(max = 760.dp).fillMaxSize()) {
        AppBar(title, back, actions)
        content()
    }
}

@Composable
internal fun SearchField(
    label: String,
    value: String,
    changed: (String) -> Unit,
    modifier: Modifier = Modifier,
    close: (() -> Unit)? = null,
) {
    OutlinedTextField(value, changed, modifier.fillMaxWidth(),
        label = { Text(label) }, singleLine = true, shape = itemShape,
        leadingIcon = { Icon(Icons.Default.Search, null) },
        trailingIcon = {
            if (close != null) ToolButton(Icons.Default.Close, "Close search", close)
            else if (value.isNotEmpty()) ToolButton(Icons.Default.Close, "Clear search", { changed("") })
        })
}

/** Keep icon-only actions discoverable with a long press or a pointer. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun IconHint(label: String, content: @Composable () -> Unit) {
    TooltipBox(
        positionProvider = TooltipDefaults.rememberTooltipPositionProvider(TooltipAnchorPosition.Above),
        tooltip = { PlainTooltip { Text(label) } },
        state = rememberTooltipState(),
        content = content,
    )
}

@Composable
internal fun ToolButton(
    icon: ImageVector,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    tint: Color = LocalContentColor.current,
    enabled: Boolean = true,
) {
    IconHint(label) {
        IconButton(onClick, modifier.size(48.dp), enabled = enabled) {
            Icon(icon, label, tint = if (enabled) tint else tint.copy(alpha = .38f))
        }
    }
}

@Composable
internal fun FavoriteButton(checked: Boolean, label: String, enabled: Boolean, toggle: () -> Unit) {
    IconToggleButton(checked, { toggle() }, enabled = enabled) {
        Icon(if (checked) Icons.Default.Favorite else Icons.Default.FavoriteBorder, label,
            tint = if (checked) MaterialTheme.colorScheme.secondary else LocalContentColor.current)
    }
}

@Composable
internal fun Panel(
    modifier: Modifier = Modifier,
    color: Color = MaterialTheme.colorScheme.surfaceContainer,
    content: @Composable ColumnScope.() -> Unit,
) {
    Surface(modifier.fillMaxWidth(), shape = panelShape, color = color,
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = .68f))) {
        Column(content = content)
    }
}

@Composable
internal fun SectionTitle(label: String, modifier: Modifier = Modifier) {
    Text(label, modifier.padding(start = 4.dp, top = 6.dp, bottom = 3.dp).semantics { heading() },
        color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.labelLarge)
}

@Composable
internal fun Note(text: String, modifier: Modifier = Modifier, danger: Boolean = false) {
    Text(text, modifier, style = MaterialTheme.typography.bodyMedium,
        color = if (danger) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant)
}

@Composable
internal fun ItemRow(
    label: String,
    modifier: Modifier = Modifier,
    detail: String? = null,
    icon: ImageVector? = null,
    enabled: Boolean = true,
    destructive: Boolean = false,
    action: (() -> Unit)? = null,
    compact: Boolean = false,
    end: @Composable RowScope.() -> Unit = {},
) {
    val colors = MaterialTheme.colorScheme
    val foreground = when {
        !enabled -> colors.onSurfaceVariant.copy(alpha = .65f)
        destructive -> colors.error
        else -> colors.onSurface
    }
    val tap = if (action == null) Modifier else Modifier.clickable(enabled, role = Role.Button, onClick = action)
    Row(modifier.fillMaxWidth().then(tap).heightIn(min = if (compact) 48.dp else 54.dp)
        .padding(horizontal = if (compact) 6.dp else 16.dp, vertical = if (compact) 4.dp else 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(if (compact) 6.dp else 12.dp)) {
        if (icon != null) Icon(icon, null, Modifier.size(23.dp), tint = if (destructive) foreground else colors.primary)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(label, color = foreground,
                style = if (compact) MaterialTheme.typography.bodyMedium else MaterialTheme.typography.bodyLarge)
            if (!detail.isNullOrBlank()) Note(detail)
        }
        end()
    }
}

@Composable
internal fun PageLink(label: String, detail: String? = null, icon: ImageVector? = null, action: () -> Unit) {
    ItemRow(label, detail = detail, icon = icon, action = action) {
        Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Keep the whole row tappable and announce the state to TalkBack. */
@Composable
internal fun Disclosure(label: String, detail: String, content: @Composable () -> Unit) {
    var open by rememberSaveable { mutableStateOf(false) }
    val state = if (open) "Expanded" else "Collapsed"
    ItemRow(label, Modifier.semantics { stateDescription = state }, detail,
        action = { open = !open }) {
        Icon(Icons.Default.ArrowDropDown, null, Modifier.rotate(if (open) 180f else 0f))
    }
    if (open) content()
}

@Composable
internal fun ToggleRow(
    label: String,
    checked: Boolean,
    detail: String? = null,
    enabled: Boolean = true,
    compact: Boolean = false,
    changed: (Boolean) -> Unit,
) {
    ItemRow(label, Modifier.toggleable(checked, enabled, Role.Switch, onValueChange = changed),
        detail = detail, enabled = enabled, compact = compact) {
        Switch(checked, onCheckedChange = null, enabled = enabled)
    }
}

@Composable
internal fun Prompt(
    title: String,
    message: String,
    confirm: String,
    cancel: () -> Unit,
    modifier: Modifier = Modifier,
    destructive: Boolean = false,
    enabled: Boolean = true,
    cancelLabel: String = "Cancel",
    onConfirm: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = cancel,
        title = { Text(title) },
        text = { Text(message, Modifier.verticalScroll(rememberScrollState())) },
        confirmButton = {
            TextButton(onClick = onConfirm, modifier = modifier, enabled = enabled) {
                Text(confirm, color = if (destructive) MaterialTheme.colorScheme.error else Color.Unspecified)
            }
        },
        dismissButton = { TextButton(onClick = cancel) { Text(cancelLabel) } },
    )
}
