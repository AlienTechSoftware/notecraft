package com.alientechsoftware.notecraft

import androidx.compose.ui.text.TextRange
import com.alientechsoftware.notecraft.engine.Block
import com.alientechsoftware.notecraft.engine.PageDoc
import com.alientechsoftware.notecraft.ui.PageEditor
import org.junit.Assert.assertEquals
import org.junit.Test

class DictationTest {
    private fun editor(vararg blocks: Block) = PageEditor(
        PageDoc(
            path = "page", format = "html", title = "T", hasTitle = true, readOnly = false, editable = true, dir = null, body = "",
            blocks = blocks.toList(), boxes = null, boxesInText = false,
        ),
    )

    @Test
    fun wordsGoInAtTheCaretWithASpaceAfterAWord() {
        val ed = editor(Block.paragraph("Buy milk"))
        ed.focused = 0
        ed.selection = TextRange(8)
        ed.insertDictated("and bread")
        assertEquals("Buy milk and bread", ed.blocks[0].plainText)
    }

    @Test
    fun noSpaceIsAddedAfterOneOrAtTheStart() {
        val ed = editor(Block.paragraph("Buy "))
        ed.focused = 0
        ed.selection = TextRange(4)
        ed.insertDictated("  eggs ")
        assertEquals("Buy eggs", ed.blocks[0].plainText)
        val empty = editor(Block.paragraph())
        empty.focused = 0
        empty.selection = TextRange(0)
        empty.insertDictated("Hello")
        assertEquals("Hello", empty.blocks[0].plainText)
    }

    @Test
    fun aSpaceGoesAfterTheWordsWhenAWordFollowsButNotBeforeAStop() {
        val ed = editor(Block.paragraph("Buy milk."))
        ed.focused = 0
        ed.selection = TextRange(4)
        ed.insertDictated("fresh")
        assertEquals("Buy fresh milk.", ed.blocks[0].plainText)
        ed.selection = TextRange(14)
        ed.insertDictated("today")
        assertEquals("Buy fresh milk today.", ed.blocks[0].plainText)
    }

    @Test
    fun theSelectionIsReplacedAndWithNoCaretTheWordsGoOnTheFirstLine() {
        val ed = editor(Block.paragraph("Buy milk now"))
        ed.focused = 0
        ed.selection = TextRange(4, 8)
        ed.insertDictated("tea")
        assertEquals("Buy tea now", ed.blocks[0].plainText)
        val none = editor(Block.paragraph("First"))
        none.insertDictated("more")
        assertEquals("First more", none.blocks[0].plainText)
    }
}
