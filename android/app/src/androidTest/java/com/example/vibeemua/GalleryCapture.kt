package com.example.vibeemua

import android.graphics.Bitmap
import androidx.compose.ui.test.junit4.ComposeTestRule
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File

internal val galleryEnabled: Boolean
    get() = InstrumentationRegistry.getArguments().getString("gallery") == "true"

/** Capture only during an explicit gallery run while our app has focus. */
internal fun ComposeTestRule.captureGallery(
    name: String,
    beforeCapture: () -> Unit = {},
    validate: (Bitmap) -> Unit = {},
) {
    if (!galleryEnabled) return
    val instrumentation = InstrumentationRegistry.getInstrumentation()
    val automation = instrumentation.uiAutomation
    val context = instrumentation.targetContext
    Thread.sleep(1100)
    waitUntil(10_000) {
        beforeCapture()
        automation.rootInActiveWindow?.packageName == context.packageName
    }
    Thread.sleep(320)
    check(automation.rootInActiveWindow?.packageName == context.packageName)
    val bitmap = checkNotNull(automation.takeScreenshot())
    try {
        validate(bitmap)
        File(context.getExternalFilesDir(null), "android-$name.png").outputStream().use { bitmap.writePng(it) }
    } finally {
        bitmap.recycle()
    }
}
