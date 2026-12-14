package com.alientechsoftware.notecraft.engine

/**
 * Editing a line of marked text: the page view edits a block's words as plain text, and these
 * functions carry the marks (bold, colour, links...) through each change. Pure functions, so
 * the unit tests cover them on the host.
 */
object SpanEdit {
    /** The marks a span can carry, as the toolbar toggles them. */
    enum class Mark { Bold, Italic, Underline, Strike }

    /**
     * Adjacent spans of words with the same marks become one, and empty spans go (one empty span
     * stays). A picture in a line with no words of its own (no alt text) is empty but stays, and
     * pictures are never joined: two of the same picture side by side are two pictures.
     */
    fun normalize(spans: List<Span>): List<Span> {
        val out = ArrayList<Span>()
        for (s in spans) {
            if (s.text.isEmpty() && s.image == null) continue
            val last = out.lastOrNull()
            if (last != null && last.image == null && s.image == null && last.sameMarks(s.copy(text = last.text))) {
                out[out.size - 1] = last.copy(text = last.text + s.text)
            } else {
                out += s
            }
        }
        if (out.isEmpty()) out += (spans.firstOrNull()?.copy(text = "") ?: Span(""))
        return out
    }

    /**
     * The spans after the text changed from [old] to [new] by one edit (typing, deleting,
     * pasting or a keyboard's correction): the common start and end keep their marks, the
     * removed part goes, and inserted text takes the marks of the character before it (of the
     * first character when it is typed at the very start), or [look] when one is given: the
     * marks picked on the toolbar with nothing selected, for the next words typed.
     *
     * [caret] is where the field put the caret after the edit, or -1 when it isn't known. Among
     * edits that give the same text it picks the one ending at the caret, so deleting one of two
     * like characters takes the one deleted, with its marks, and leaves the other its own.
     */
    fun applyEdit(spans: List<Span>, old: String, new: String, look: Span? = null, caret: Int = -1): List<Span> {
        if (old == new) return spans
        var (start, endOld, endNew) = editRange(old, new, Int.MAX_VALUE)
        if (caret in 0..new.length) {
            val (s, eo, en) = editRange(old, new, caret)
            // Only when it changes no more than the shortest edit: a caret away from the edit
            // (a keyboard correcting the word before it) leaves the shortest one.
            if (eo - s + en - s <= endOld - start + endNew - start) {
                start = s; endOld = eo; endNew = en
            }
        }
        val inserted = new.substring(start, endNew)
        // An edit inside an inline picture's alt text changes the alt text, and the picture stays one.
        var pos = 0
        for ((i, s) in spans.withIndex()) {
            val end = pos + s.text.length
            if (s.image != null && start >= pos && endOld <= end && start < end && endOld > pos && (start > pos || endOld < end)) {
                val alt = s.text.substring(0, start - pos) + inserted + s.text.substring(endOld - pos)
                return normalize(spans.toMutableList().also { it[i] = s.copy(text = alt) })
            }
            pos = end
        }
        val before = splitAt(spans, start).first
        val after = splitAt(spans, endOld).second
        val marks = look?.takeIf { inserted.isNotEmpty() }
            ?: before.lastOrNull { it.text.isNotEmpty() } ?: after.firstOrNull { it.text.isNotEmpty() } ?: spans.firstOrNull() ?: Span("")
        // Inserted text never carries an inline picture's or a link's identity on by accident:
        // typing after a link continues plain text with the same look, as editors do.
        val typed = marks.copy(text = inserted, image = null, link = if (inserted.isEmpty()) marks.link else null)
        return normalize(before + typed + after)
    }

    /**
     * Where [old] and [new] differ: the first character changed, and where the change ends in
     * each. The common start goes no further than [caret], and the common end no nearer the start
     * than it, so the change takes in the caret's place.
     */
    private fun editRange(old: String, new: String, caret: Int): Triple<Int, Int, Int> {
        var start = 0
        val limit = minOf(old.length, new.length, caret)
        while (start < limit && old[start] == new[start]) start++
        var endOld = old.length
        var endNew = new.length
        while (endOld > start && endNew > maxOf(start, if (caret == Int.MAX_VALUE) 0 else caret) && old[endOld - 1] == new[endNew - 1]) {
            endOld--
            endNew--
        }
        return Triple(start, endOld, endNew)
    }

    /**
     * The spans before and after character [at] (clamped to the text). Words split at [at]; an
     * inline picture is never cut in two: a place inside its alt text goes to its nearer edge,
     * so the picture is wholly on one side.
     */
    fun splitAt(spans: List<Span>, at: Int): Pair<List<Span>, List<Span>> {
        val before = ArrayList<Span>()
        val after = ArrayList<Span>()
        var pos = 0
        for (s in spans) {
            val end = pos + s.text.length
            when {
                end <= at -> before += s
                pos >= at -> after += s
                s.image != null -> if (at - pos < end - at) after += s else before += s
                else -> {
                    before += s.copy(text = s.text.substring(0, at - pos))
                    after += s.copy(text = s.text.substring(at - pos))
                }
            }
            pos = end
        }
        // The marks an empty side keeps are the line's first, never a picture of its own.
        val emptyMarks = (spans.firstOrNull() ?: Span("")).copy(text = "", image = null)
        return normalize(before.ifEmpty { listOf(emptyMarks) }) to normalize(after.ifEmpty { listOf(emptyMarks) })
    }

    fun has(s: Span, mark: Mark) = when (mark) {
        Mark.Bold -> s.bold
        Mark.Italic -> s.italic
        Mark.Underline -> s.underline
        Mark.Strike -> s.strike
    }

    fun set(s: Span, mark: Mark, on: Boolean) = when (mark) {
        Mark.Bold -> s.copy(bold = on)
        Mark.Italic -> s.copy(italic = on)
        Mark.Underline -> s.copy(underline = on)
        Mark.Strike -> s.copy(strike = on)
    }

    /**
     * Turns [mark] on for characters [start] to [end], or off when they all have it already.
     * An empty range changes nothing.
     */
    fun toggle(spans: List<Span>, start: Int, end: Int, mark: Mark): List<Span> {
        val a = minOf(start, end).coerceAtLeast(0)
        val b = maxOf(start, end)
        if (a == b) return spans
        val (before, middle, after) = cut(spans, a, b)
        val on = !middle.filter { it.text.isNotEmpty() }.all { has(it, mark) }
        return normalize(before + middle.map { set(it, mark, on) } + after)
    }

    /** Whether characters [start] to [end] all carry [mark]; for an empty range, the character before. */
    fun active(spans: List<Span>, start: Int, end: Int, mark: Mark): Boolean {
        val a = minOf(start, end)
        val b = maxOf(start, end)
        if (a == b) {
            val (before, after) = splitAt(spans, a)
            val near = before.lastOrNull { it.text.isNotEmpty() } ?: after.firstOrNull { it.text.isNotEmpty() } ?: return false
            return has(near, mark)
        }
        val middle = cut(spans, a, b).second.filter { it.text.isNotEmpty() }
        return middle.isNotEmpty() && middle.all { has(it, mark) }
    }

    /**
     * The word the caret at [at] stands inside, as start and end, or null when the caret is at a
     * word's edge, between words or on an empty line. With nothing selected the toolbar changes
     * that word, as word processors do; elsewhere it sets the look of what is typed next.
     */
    fun wordAround(text: String, at: Int): Pair<Int, Int>? {
        fun inWord(i: Int) = i in text.indices && (text[i].isLetterOrDigit() || text[i] == '\'' || text[i] == '\u2019')
        if (!inWord(at - 1) || !inWord(at)) return null
        var start = at
        while (inWord(start - 1)) start--
        var end = at
        while (inWord(end)) end++
        return start to end
    }

    /** Where [query] occurs in [text], ignoring case, one after another without overlapping. */
    fun occurrences(text: String, query: String): List<IntRange> {
        if (query.isEmpty()) return emptyList()
        val out = ArrayList<IntRange>()
        var from = 0
        while (true) {
            val at = text.indexOf(query, from, ignoreCase = true)
            if (at < 0) break
            out += at until at + query.length
            from = at + query.length
        }
        return out
    }

    /** Changes characters [start] to [end] with [change] (a colour, a highlight, a font, a size). */
    fun apply(spans: List<Span>, start: Int, end: Int, change: (Span) -> Span): List<Span> {
        val a = minOf(start, end).coerceAtLeast(0)
        val b = maxOf(start, end)
        if (a == b) return spans
        val (before, middle, after) = cut(spans, a, b)
        return normalize(before + middle.map(change) + after)
    }

    /**
     * The spans before character [a], from [a] to [b], and after [b], each place measured from
     * the line's start, so a picture moved to one side of a place never shifts the other.
     */
    fun cut(spans: List<Span>, a: Int, b: Int): Triple<List<Span>, List<Span>, List<Span>> {
        val (head, after) = splitAt(spans, b)
        val (before, middle) = splitAt(head, a)
        return Triple(before, middle, after)
    }

    /** The span the characters [start] to [end] start with; for an empty range, the character before. */
    fun at(spans: List<Span>, start: Int, end: Int): Span? {
        val a = minOf(start, end)
        val b = maxOf(start, end)
        val (before, after) = splitAt(spans, a)
        if (a == b) return before.lastOrNull { it.text.isNotEmpty() } ?: after.firstOrNull { it.text.isNotEmpty() } ?: spans.firstOrNull()
        return after.firstOrNull { it.text.isNotEmpty() }
    }
}
