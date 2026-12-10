package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.engine.Block
import com.alientechsoftware.notecraft.engine.PageDoc
import com.alientechsoftware.notecraft.engine.Span
import com.alientechsoftware.notecraft.engine.SpanEdit
import com.alientechsoftware.notecraft.engine.SpanEdit.Mark
import com.alientechsoftware.notecraft.engine.TreeNode
import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SpanEditTest {
    private val line = listOf(Span("Buy "), Span("milk", bold = true), Span(" today"))

    private fun text(spans: List<Span>) = spans.joinToString("") { it.text }

    @Test
    fun typingInsideABoldWordStaysBold() {
        val after = SpanEdit.applyEdit(line, "Buy milk today", "Buy milky today")
        assertEquals("Buy milky today", text(after))
        assertEquals(listOf(Span("Buy "), Span("milky", bold = true), Span(" today")), after)
    }

    @Test
    fun typingAfterABoldWordContinuesBold() {
        val after = SpanEdit.applyEdit(line, "Buy milk today", "Buy milk! today")
        assertEquals(Span("milk!", bold = true), after[1])
    }

    @Test
    fun typingAtTheStartTakesTheFirstMarks() {
        val bold = listOf(Span("Hi", bold = true))
        assertEquals(listOf(Span("Oh Hi", bold = true)), SpanEdit.applyEdit(bold, "Hi", "Oh Hi"))
    }

    @Test
    fun deletingAcrossSpansJoinsWhatIsLeft() {
        val after = SpanEdit.applyEdit(line, "Buy milk today", "Buy today")
        assertEquals("Buy today", text(after))
        assertEquals(listOf(Span("Buy today")), after)
    }

    @Test
    fun deletingEverythingKeepsOneEmptySpanWithTheMarks() {
        val bold = listOf(Span("x", bold = true))
        assertEquals(listOf(Span("", bold = true)), SpanEdit.applyEdit(bold, "x", ""))
    }

    @Test
    fun aKeyboardCorrectionReplacesTheWord() {
        val after = SpanEdit.applyEdit(listOf(Span("teh cat")), "teh cat", "the cat")
        assertEquals(listOf(Span("the cat")), after)
    }

    @Test
    fun typingAfterALinkIsPlainText() {
        val linked = listOf(Span("site", link = "https://example.com"))
        val after = SpanEdit.applyEdit(linked, "site", "site now")
        assertEquals(listOf(Span("site", link = "https://example.com"), Span(" now")), after)
    }

    @Test
    fun accentedLettersAndEmojiAreOrdinaryText() {
        // Spanish accents (issue reports on the sibling apps) and a surrogate pair.
        val after = SpanEdit.applyEdit(listOf(Span("cancion")), "cancion", "canción 😀")
        assertEquals("canción 😀", text(after))
    }

    @Test
    fun toggleTurnsAMarkOnThenOff() {
        val plain = listOf(Span("hello world"))
        val on = SpanEdit.toggle(plain, 0, 5, Mark.Bold)
        assertEquals(listOf(Span("hello", bold = true), Span(" world")), on)
        assertTrue(SpanEdit.active(on, 0, 5, Mark.Bold))
        assertFalse(SpanEdit.active(on, 0, 8, Mark.Bold))
        assertEquals(plain, SpanEdit.toggle(on, 0, 5, Mark.Bold))
        assertEquals(plain, SpanEdit.toggle(plain, 3, 3, Mark.Bold))
    }

    @Test
    fun theCaretsWordIsFoundOnlyInsideAWord() {
        val text = "Buy milk, don't wait"
        assertEquals(4 to 8, SpanEdit.wordAround(text, 6))
        assertEquals(10 to 15, SpanEdit.wordAround(text, 12))
        // At a word's start or end, or between words, there is no word: the look waits for typing.
        assertEquals(null, SpanEdit.wordAround(text, 4))
        assertEquals(null, SpanEdit.wordAround(text, 8))
        assertEquals(null, SpanEdit.wordAround(text, 3))
        assertEquals(null, SpanEdit.wordAround("", 0))
        assertEquals(null, SpanEdit.wordAround(text, 99))
    }

    @Test
    fun aPickedLookGoesOnTheNextWordsTyped() {
        val bold = Span("", bold = true)
        val typed = SpanEdit.applyEdit(listOf(Span("Hike")), "Hike", "Hike now", bold)
        assertEquals(listOf(Span("Hike"), Span(" now", bold = true)), typed)
        // A deletion has nothing to put the look on.
        assertEquals(listOf(Span("Hik")), SpanEdit.applyEdit(listOf(Span("Hike")), "Hike", "Hik", bold))
        // An empty line takes it too.
        assertEquals(listOf(Span("x", bold = true)), SpanEdit.applyEdit(listOf(Span("")), "", "x", bold))
    }

    @Test
    fun findOnPageMatchesIgnoreCaseAndDoNotOverlap() {
        assertEquals(listOf(0..2, 8..10), SpanEdit.occurrences("Tea and tea", "TEA"))
        assertEquals(listOf(0..1, 2..3), SpanEdit.occurrences("aaaa", "aa"))
        assertEquals(emptyList<IntRange>(), SpanEdit.occurrences("milk", ""))
        assertEquals(emptyList<IntRange>(), SpanEdit.occurrences("milk", "bread"))
    }

    @Test
    fun splitKeepsMarksOnBothSides() {
        val (a, b) = SpanEdit.splitAt(line, 6)
        assertEquals(listOf(Span("Buy "), Span("mi", bold = true)), a)
        assertEquals(listOf(Span("lk", bold = true), Span(" today")), b)
        val (start, all) = SpanEdit.splitAt(line, 0)
        assertEquals("", text(start))
        assertEquals(line, all)
    }

    @Test
    fun blocksSurviveTheTripThroughJson() {
        val blocks = listOf(
            Block("heading", spans = listOf(Span("Plan")), level = 2),
            Block("item", spans = line, task = true, depth = 1, number = 0),
            Block("item", spans = listOf(Span("one")), ordered = true, number = 3, style = "roman"),
            Block("code", lang = "rust", text = "fn main() {}"),
            Block("table", head = listOf(listOf(Span("a"))), rows = listOf(listOf(listOf(Span("1", italic = true))))),
            Block("image", src = "assets/cat.png", alt = "a cat", width = 120.0),
            Block("rule", emoji = listOf("👍")),
        )
        val back = Block.parseList(JSONArray(Block.listToJson(blocks)))
        assertEquals(blocks, back)
    }

    @Test
    fun aPageAndTheTreeParseLeniently() {
        val doc = PageDoc.parse("nb/s/p", """{"format":"cmgfm","title":"T","editable":true,"blocks":[{"t":"paragraph","spans":[{"text":"x"}]},{"t":""},7],"boxes":null}""")
        assertEquals("cmgfm", doc.format)
        assertEquals(listOf(Block.paragraph("x")), doc.blocks)
        assertEquals(null, doc.boxes)
        val tree = TreeNode.parseList("""[{"path":"a","kind":"notebook","title":"A","children":[{"path":"a/s","kind":"section","children":[{"path":"a/s/p","kind":"page","children":[{"path":"a/s/p/q","kind":"page"}]}]}]}]""")
        assertEquals("a/s/p/q", tree.single().find("a/s/p/q")?.path)
        assertEquals(listOf("a/s/p" to 0, "a/s/p/q" to 1), tree.single().children.single().pagesWithDepth().map { it.first.path to it.second })
        assertEquals(emptyList<TreeNode>(), TreeNode.parseList("not json"))
    }
}
