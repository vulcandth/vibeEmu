package com.example.vibeemua

import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.*
import androidx.compose.animation.core.SeekableTransitionState
import androidx.compose.animation.core.rememberTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp

/** Only the committed page handles Back, requests focus or starts work.
 * A preview may be drawn while the user is still deciding where to go. */
internal val LocalPageActive = compositionLocalOf { true }
private class BackPreview(val seek: suspend (Float) -> Unit, val release: () -> Unit)
private val LocalBackPreview = compositionLocalOf<BackPreview?> { null }

@Composable
internal fun PageBackHandler(back: () -> Unit) {
    val preview = LocalBackPreview.current
    val currentBack by rememberUpdatedState(back)
    val active by rememberUpdatedState(LocalPageActive.current)
    PredictiveBackHandler(enabled = active) { events ->
        try {
            events.collect { event -> preview?.seek?.invoke(event.progress) }
            // Button navigation completes the flow without any progress events.
            // A canceled gesture throws before reaching the navigation action.
            if (active) currentBack()
        } finally {
            preview?.release?.invoke()
        }
    }
}

@Composable
internal fun <T : Any> ScreenTransition(
    page: T,
    parent: (T) -> T?,
    modifier: Modifier = Modifier,
    depth: (T) -> Int = { if (parent(it) == null) 0 else 1 },
    onBack: () -> Unit = {},
    content: @Composable (T) -> Unit,
) {
    val state = remember { SeekableTransitionState(page) }
    val transition = rememberTransition(state, label = "Page")
    val destination = parent(page)
    var swiping by remember(page) { mutableStateOf(false) }
    val preview = if (destination == null) LocalBackPreview.current else remember(page, destination) {
        BackPreview(seek = { progress ->
            swiping = true
            // Keep part of the foreground visible until the user lets go.
            state.seekTo(progress.coerceIn(0f, 1f) * .75f, destination)
        }, release = { swiping = false })
    }
    // This also rolls back a canceled swipe or a Back action refused by a
    // busy editor. Playback and save state always follow the committed page.
    LaunchedEffect(page, swiping) { if (!swiping) state.animateTo(page) }
    val direction = if (LocalLayoutDirection.current == LayoutDirection.Ltr) 1 else -1
    val active = LocalPageActive.current
    // The outgoing page stops handling input one composition before the
    // next one can register its callbacks. Keep a handler across that gap
    // so a quick second Back cannot send the player to the home screen.
    // The active page can override this for an editor or busy operation.
    if (destination != null) CompositionLocalProvider(LocalBackPreview provides preview) {
        PageBackHandler(onBack)
    }
    transition.AnimatedContent(
        modifier = modifier.fillMaxSize().clipToBounds(),
        contentAlignment = Alignment.TopCenter,
        transitionSpec = {
            // A predictive swipe can stop at any point. Reveal the parent
            // behind an opaque page so two sets of labels never blend.
            val back = depth(targetState) < depth(initialState)
            val sign = if (back) -direction else direction
            val enter = slideInHorizontally(tween(240)) { sign * it / if (back) 10 else 1 }
            val leave = slideOutHorizontally(tween(240)) { -sign * it / if (back) 1 else 10 }
            (enter togetherWith leave).using(null).apply { targetContentZIndex = depth(targetState).toFloat() }
        },
    ) { shown ->
        val current = active && shown == page
        val input = if (current) Modifier else Modifier.clearAndSetSemantics {}.pointerInput(Unit) {
            awaitPointerEventScope {
                while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() }
            }
        }
        CompositionLocalProvider(LocalPageActive provides current, LocalBackPreview provides preview) {
            val edge = if (state.currentState == state.targetState) Modifier else Modifier.shadow(6.dp)
            Box(input.fillMaxSize().then(edge).background(MaterialTheme.colorScheme.background),
                contentAlignment = Alignment.TopCenter) { content(shown) }
        }
    }
}

/** The detail may have been dismissed while its closing animation is still
 * visible. Keep its data for that animation without retaining the editor. */
@Composable
internal fun <T : Any> DetailTransition(
    item: T?,
    modifier: Modifier = Modifier,
    list: @Composable () -> Unit,
    detail: @Composable (T) -> Unit,
) {
    ScreenTransition(item != null, { if (it) false else null }, modifier) { opened ->
        if (opened) {
            val last = remember { mutableStateOf(item) }
            if (item != null) SideEffect { last.value = item }
            (item ?: last.value)?.let { detail(it) }
        } else list()
    }
}
