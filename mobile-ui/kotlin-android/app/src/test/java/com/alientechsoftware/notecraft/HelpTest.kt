package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.engine.TreeNode
import com.alientechsoftware.notecraft.ui.helpSection
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class HelpTest {
    private fun node(path: String, kind: String, vararg children: TreeNode) =
        TreeNode(path = path, kind = kind, title = path.substringAfterLast('/'), color = null, format = null, id = path, readOnly = false, children = children.toList())

    private val welcome = node(
        "welcome-to-notecraft", "notebook",
        node("welcome-to-notecraft/00-start", "section"),
        node("welcome-to-notecraft/10-en", "section-group", node("welcome-to-notecraft/10-en/how-to", "section")),
        node("welcome-to-notecraft/23-he", "section-group", node("welcome-to-notecraft/23-he/how-to", "section")),
    )
    private val mine = node("trip", "notebook", node("trip/days", "section"))

    @Test
    fun helpOpensTheHowToPagesInThePhonesLanguage() {
        assertEquals("welcome-to-notecraft/23-he/how-to", helpSection(listOf(mine, welcome), "he-IL"))
        assertEquals("welcome-to-notecraft/10-en/how-to", helpSection(listOf(mine, welcome), "en-GB"))
    }

    @Test
    fun aLanguageWithoutPagesGetsEnglish() {
        assertEquals("welcome-to-notecraft/10-en/how-to", helpSection(listOf(welcome), "sw-KE"))
    }

    @Test
    fun withoutTheWelcomeNotebookThereIsNoHelpToOpen() {
        assertNull(helpSection(listOf(mine), "en-US"))
    }
}
