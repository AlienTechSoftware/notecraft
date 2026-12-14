package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.ui.NAME_FORBIDDEN
import com.alientechsoftware.notecraft.ui.nameProblem
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class NameRulesTest {
    @Test
    fun plainNamesAreFine() {
        for (name in listOf("Work", "Trip to Lisbon", "  Notes 2026  ", "Café", "a.b", "Q1-Q2 (draft)", "日本語")) {
            assertNull(name, nameProblem(name))
        }
    }

    @Test
    fun eachForbiddenCharacterIsRefused() {
        assertEquals(12, NAME_FORBIDDEN.length)
        for (ch in "\\/#&?*:<>|\"%") assertNotNull("$ch", nameProblem("a${ch}b"))
    }

    @Test
    fun aDotAtEitherEndIsRefused() {
        for (name in listOf(".hidden", "end.", " . ", "...")) assertNotNull(name, nameProblem(name))
    }

    @Test
    fun aBlankNameIsRefused() {
        assertNotNull(nameProblem(""))
        assertNotNull(nameProblem("   "))
    }
}
