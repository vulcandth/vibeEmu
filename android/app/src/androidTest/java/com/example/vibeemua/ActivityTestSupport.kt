package com.example.vibeemua

import androidx.compose.ui.test.SemanticsNodeInteractionCollection

/** During launch or recreation, Android can resume the Activity before
 * Compose registers its first root. Keep polling until the requested node
 * exists. Use only for positive waitUntil checks, never to assert absence. */
internal fun SemanticsNodeInteractionCollection.hasMatch() =
    fetchSemanticsNodes(atLeastOneRootRequired = false).isNotEmpty()
