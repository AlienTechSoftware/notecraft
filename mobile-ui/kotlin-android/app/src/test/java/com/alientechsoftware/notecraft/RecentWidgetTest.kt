package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.ui.RecentWidget
import com.alientechsoftware.notecraft.ui.WidgetPage
import org.junit.Assert.assertEquals
import org.junit.Test

class RecentWidgetTest {
    @Test
    fun theKeptListIsReadBackInOrder() {
        val json = """[{"path":"trip/days/monday","title":"Monday","place":"Days · Trip"},{"path":"trip/days/tuesday","title":"","place":"Days · Trip"}]"""
        assertEquals(
            listOf(WidgetPage("trip/days/monday", "Monday", "Days · Trip"), WidgetPage("trip/days/tuesday", "Untitled page", "Days · Trip")),
            RecentWidget.parse(json),
        )
    }

    @Test
    fun nothingKeptOrSomethingUnreadableShowsNoPages() {
        assertEquals(emptyList<WidgetPage>(), RecentWidget.parse(null))
        assertEquals(emptyList<WidgetPage>(), RecentWidget.parse("not json"))
        assertEquals("a row without a page is left out", 1, RecentWidget.parse("""[{"title":"No path"},{"path":"a/b/c","title":"Kept"}]""").size)
    }
}
