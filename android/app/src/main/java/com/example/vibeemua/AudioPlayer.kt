package com.example.vibeemua

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import kotlinx.coroutines.*
import kotlin.math.max

/** The worker that creates the track is the only owner allowed to release it.
 * This also closes tracks created during a rotation or a pause. */
internal class AudioPlayer(private val emulator: Emulator) {
    private val sampleRate = 44_100
    private val channels = AudioFormat.CHANNEL_OUT_STEREO
    private val encoding = AudioFormat.ENCODING_PCM_16BIT
    private val frameBuf = ShortArray(512 * 2)

    suspend fun play() = withContext(Dispatchers.IO) {
        var track: AudioTrack? = null
        try {
            while (isActive) {
                val frames = emulator.drainAudio(frameBuf)
                if (frames <= 0) {
                    delay(3)
                    continue
                }
                // Keep draining during fast-forward so a full FIFO cannot play
                // back a stale burst when normal speed resumes.
                if (emulator.isPaused() || emulator.speedPercent != 100 || emulator.outputVolume <= 0) {
                    track?.takeIf { it.playState == AudioTrack.PLAYSTATE_PLAYING }?.let { it.pause(); it.flush() }
                    continue
                }
                val output = track ?: buildTrack().also { track = it }
                if (output.playState != AudioTrack.PLAYSTATE_PLAYING) output.play()
                val samples = frames * 2
                scaleStereo(frameBuf, samples, emulator.outputVolume, emulator.monoOutput)
                var offset = 0
                while (isActive && offset < samples) {
                    val count = output.write(frameBuf, offset, samples - offset, AudioTrack.WRITE_BLOCKING)
                    check(count > 0) { "The audio output stopped accepting samples." }
                    offset += count
                }
            }
        } finally {
            track?.release()
        }
    }

    private fun buildTrack(): AudioTrack {
        val minBuf = AudioTrack.getMinBufferSize(sampleRate, channels, encoding)
        val bufSize = max(minBuf, frameBuf.size * 2) // short -> bytes
        return AudioTrack.Builder()
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_GAME)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                    .build()
            )
            .setAudioFormat(
                AudioFormat.Builder()
                    .setSampleRate(sampleRate)
                    .setChannelMask(channels)
                    .setEncoding(encoding)
                    .build()
            )
            .setTransferMode(AudioTrack.MODE_STREAM)
            .setBufferSizeInBytes(bufSize)
            .apply {
                if (android.os.Build.VERSION.SDK_INT >= 26) {
                    setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
                }
            }
            .build()
    }
}

internal fun scaleStereo(buffer: ShortArray, count: Int, volume: Int, mono: Boolean) {
    val gain = volume.coerceIn(0, 100)
    if (gain == 100 && !mono) return
    for (i in 0 until count step 2) {
        var left = buffer[i].toInt()
        var right = buffer[i + 1].toInt()
        if (mono) {
            left = (left + right) / 2
            right = left
        }
        buffer[i] = (left * gain / 100).toShort()
        buffer[i + 1] = (right * gain / 100).toShort()
    }
}
