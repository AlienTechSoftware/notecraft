package com.alientechsoftware.notecraft.ui

import android.content.Context
import android.media.MediaRecorder
import android.os.Build
import java.io.File
import java.io.IOException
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
        var made: MediaRecorder? = null
        var out: File? = null
        // Making the recorder can fail too (no microphone service): that is no recording, not a crash.
        val started = runCatching {
            val into = newRecordingFile(context.cacheDir, stamp).also { out = it }
            val r = (if (Build.VERSION.SDK_INT >= 31) MediaRecorder(context) else @Suppress("DEPRECATION") MediaRecorder()).also { made = it }
            r.setAudioSource(MediaRecorder.AudioSource.MIC)
            r.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4)
            r.setAudioEncoder(MediaRecorder.AudioEncoder.AAC)
            r.setAudioEncodingBitRate(96_000)
            r.setAudioSamplingRate(44_100)
            r.setOutputFile(into.absolutePath)
            r.prepare()
            r.start()
        }.isSuccess
        if (!started) {
            made?.let { runCatching { it.release() } }
            out?.delete()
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

/**
 * A new file of its own in [dir] for a recording begun at [stamp]: `Recording <stamp>.m4a`, or
 * `Recording <stamp> (2).m4a` and on when that name is taken (two begun within a second). Its
 * name is the name the page gives the recording.
 */
internal fun newRecordingFile(dir: File, stamp: String): File {
    for (n in 1..999) {
        val file = File(dir, if (n == 1) "Recording $stamp.m4a" else "Recording $stamp ($n).m4a")
        if (file.createNewFile()) return file
    }
    throw IOException("no free name for a recording in $dir")
}
