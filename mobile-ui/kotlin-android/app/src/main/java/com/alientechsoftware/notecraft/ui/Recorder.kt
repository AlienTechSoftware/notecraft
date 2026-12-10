package com.alientechsoftware.notecraft.ui

import android.content.Context
import android.media.MediaRecorder
import android.os.Build
import java.io.File
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter

/**
 * INSERT > Audio: records from the microphone into a file in the app's cache, which the page
 * then takes in as an attachment. Nothing here throws: a phone without a microphone, or one
 * that refuses it, just gives no recording.
 */
class Recorder(private val context: Context) {
    private var recorder: MediaRecorder? = null
    private var file: File? = null

    val recording: Boolean get() = recorder != null

    /** Starts recording; false when the microphone could not be opened. */
    fun start(): Boolean {
        if (recorder != null) return true
        val stamp = LocalDateTime.now().format(DateTimeFormatter.ofPattern("yyyy-MM-dd HH.mm.ss"))
        val out = File(context.cacheDir, "Recording $stamp.m4a")
        val made = if (Build.VERSION.SDK_INT >= 31) MediaRecorder(context) else @Suppress("DEPRECATION") MediaRecorder()
        val started = runCatching {
            made.setAudioSource(MediaRecorder.AudioSource.MIC)
            made.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4)
            made.setAudioEncoder(MediaRecorder.AudioEncoder.AAC)
            made.setAudioEncodingBitRate(96_000)
            made.setAudioSamplingRate(44_100)
            made.setOutputFile(out.absolutePath)
            made.prepare()
            made.start()
        }.isSuccess
        if (!started) {
            runCatching { made.release() }
            out.delete()
            return false
        }
        recorder = made
        file = out
        return true
    }

    /** Stops and gives the recording, or null when there is none worth keeping. */
    fun stop(): File? {
        val made = recorder ?: return null
        val out = file
        recorder = null
        file = null
        // stop() throws when almost nothing was recorded; such a file is no use.
        val kept = runCatching { made.stop() }.isSuccess
        runCatching { made.release() }
        if (!kept || out == null || !out.exists() || out.length() == 0L) {
            out?.delete()
            return null
        }
        return out
    }
}
