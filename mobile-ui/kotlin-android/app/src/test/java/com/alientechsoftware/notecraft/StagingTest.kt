package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.ui.copyAtMost
import com.alientechsoftware.notecraft.ui.newRecordingFile
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class StagingTest {
    @get:Rule
    val folder = TemporaryFolder()

    @Test
    fun aFileWithinTheLimitIsCopiedWhole() {
        val bytes = ByteArray(200_000) { (it % 251).toByte() }
        val out = ByteArrayOutputStream()
        assertTrue(copyAtMost(ByteArrayInputStream(bytes), out, bytes.size.toLong()))
        assertTrue(bytes.contentEquals(out.toByteArray()))
    }

    @Test
    fun aFileOverTheLimitStopsThere() {
        val out = ByteArrayOutputStream()
        assertFalse(copyAtMost(ByteArrayInputStream(ByteArray(200_001)), out, 200_000))
        assertTrue("no more than the limit is written", out.size() <= 200_000)
        assertTrue("an empty file fits", copyAtMost(ByteArrayInputStream(ByteArray(0)), ByteArrayOutputStream(), 0))
    }

    @Test
    fun twoRecordingsBegunInOneSecondGetFilesOfTheirOwn() {
        val dir = folder.root
        val first = newRecordingFile(dir, "2026-12-10 10.00.00")
        val second = newRecordingFile(dir, "2026-12-10 10.00.00")
        assertEquals("Recording 2026-12-10 10.00.00.m4a", first.name)
        assertEquals("Recording 2026-12-10 10.00.00 (2).m4a", second.name)
        assertNotEquals(first, second)
        assertTrue(first.exists() && second.exists())
    }
}
