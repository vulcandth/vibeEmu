package com.example.vibeemua

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.net.Uri
import android.os.Build
import androidx.core.graphics.scale
import java.io.File
import kotlin.math.roundToInt

internal const val ART_NAME = "box-art.png"
internal const val ART_LIMIT = 2 * 1024 * 1024
private const val MAX_SIDE = 512
private const val INPUT_LIMIT = 16 * 1024 * 1024
private const val ART_ERROR = "Choose a PNG, JPEG or WebP image up to 16 MiB and 8192 pixels per side."

private fun File.imageInfo() = BitmapFactory.Options().apply {
    inJustDecodeBounds = true
    BitmapFactory.decodeFile(absolutePath, this)
}

/** Both platform decoders keep small images at their native size. */
private fun coverSize(width: Int, height: Int): Pair<Int, Int> {
    val ratio = minOf(1f, MAX_SIDE.toFloat() / maxOf(width, height))
    return (width * ratio).roundToInt().coerceAtLeast(1) to
        (height * ratio).roundToInt().coerceAtLeast(1)
}

/** Read the document once, on the library dispatcher. Only the reduced
 * picture is kept. No retained URI access or metadata from the source. */
internal fun Context.readBoxArt(uri: Uri): Bitmap {
    val staged = File.createTempFile("art-", ".image", cacheDir)
    try {
        staged.outputStream().use { output -> openDocument(uri).use { it.copyLimited(output, INPUT_LIMIT) } }
        val info = staged.imageInfo()
        require(info.outMimeType in listOf("image/png", "image/jpeg", "image/webp") &&
            info.outWidth in 1..8192 && info.outHeight in 1..8192) { ART_ERROR }
        if (Build.VERSION.SDK_INT >= 28) {
            // ImageDecoder also applies the orientation of photos.
            return ImageDecoder.decodeBitmap(ImageDecoder.createSource(staged)) { decoder, image, _ ->
                decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                val (width, height) = coverSize(image.size.width, image.size.height)
                decoder.setTargetSize(width, height)
            }
        }
        return staged.sampleBoxArt(info)
    } finally {
        staged.delete()
    }
}

/** Android 7 and 8 require subsampling before the final resize. Read the
 * target aspect ratio from the original dimensions, before sampling rounds. */
internal fun File.sampleBoxArt(info: BitmapFactory.Options = imageInfo()): Bitmap {
    val (width, height) = coverSize(info.outWidth, info.outHeight)
    val size = maxOf(info.outWidth, info.outHeight)
    val image = requireNotNull(BitmapFactory.decodeFile(path, BitmapFactory.Options().apply {
        inSampleSize = Integer.highestOneBit(size / MAX_SIDE).coerceAtLeast(1)
    })) { ART_ERROR }
    return if (width == image.width && height == image.height) image else image.scale(width, height)
}

internal fun File.checkBoxArt() {
    val info = imageInfo()
    require(length() in 1..ART_LIMIT.toLong() && info.outMimeType == "image/png" &&
        info.outWidth in 1..MAX_SIDE && info.outHeight in 1..MAX_SIDE &&
        BitmapFactory.decodeFile(path) != null) { "Invalid box art." }
}

internal fun File.saveBoxArt(bitmap: Bitmap) = replaceContents(validate = File::checkBoxArt) { stream ->
    check(bitmap.compress(Bitmap.CompressFormat.PNG, 100, stream)) { "Could not save the box art." }
}
