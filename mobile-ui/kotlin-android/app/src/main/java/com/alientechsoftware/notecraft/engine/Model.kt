package com.alientechsoftware.notecraft.engine

import org.json.JSONArray
import org.json.JSONObject

/**
 * The notebook tree and a page, as the bridge sends them (mobile-ui/kotlin-android/bridge/src/lib.rs and
 * blocks.rs say the shapes). Parsing is lenient: a missing field takes its default, so an older
 * or newer bridge never makes the app fail.
 */
data class TreeNode(
    val path: String,
    val kind: String,
    val title: String,
    val color: String?,
    val format: String?,
    val id: String,
    val readOnly: Boolean,
    val children: List<TreeNode>,
) {
    val isNotebook get() = kind == "notebook"
    val isGroup get() = kind == "section-group"
    val isSection get() = kind == "section"
    val isPage get() = kind == "page"

    /** The node at [p], this one or below it. */
    fun find(p: String): TreeNode? = if (path == p) this else children.firstNotNullOfOrNull { it.find(p) }

    /** Pages in order, subpages after their parent, each with its depth (0 for a top page). */
    fun pagesWithDepth(depth: Int = 0): List<Pair<TreeNode, Int>> =
        children.filter { it.isPage }.flatMap { listOf(it to depth) + it.pagesWithDepth(depth + 1) }

    companion object {
        fun parse(o: JSONObject): TreeNode = TreeNode(
            path = o.optString("path"),
            kind = o.optString("kind"),
            title = o.optString("title"),
            color = o.optNullableString("color"),
            format = o.optNullableString("format"),
            id = o.optString("id"),
            readOnly = o.optBoolean("readOnly"),
            children = o.optJSONArray("children").objects().map(::parse),
        )

        fun parseList(json: String): List<TreeNode> =
            runCatching { JSONArray(json).objects().map(::parse) }.getOrDefault(emptyList())

        /** The notebook in [tree] holding the node at [path] (or the notebook itself), or null. */
        fun notebookOf(tree: List<TreeNode>, path: String): TreeNode? = tree.firstOrNull { it.find(path) != null }

        /** The node in [tree] whose child is at [path]: a page's section or parent page, a section's notebook or group. */
        fun parentOf(tree: List<TreeNode>, path: String): TreeNode? {
            fun walk(n: TreeNode): TreeNode? = n.children.firstNotNullOfOrNull { c -> if (c.path == path) n else walk(c) }
            return tree.firstNotNullOfOrNull { walk(it) }
        }
    }
}

/** A run of text with its marks (`Span` in notecraft_formats::markdown). */
data class Span(
    val text: String,
    val bold: Boolean = false,
    val italic: Boolean = false,
    val strike: Boolean = false,
    val underline: Boolean = false,
    val code: Boolean = false,
    val math: Boolean = false,
    val script: String? = null,
    val size: Int? = null,
    val family: String? = null,
    val colour: String? = null,
    val highlight: String? = null,
    val link: String? = null,
    val image: String? = null,
) {
    /** The same marks on other text. */
    fun sameMarks(other: Span) = copy(text = other.text) == other

    fun toJson(): JSONObject = JSONObject().apply {
        put("text", text)
        if (bold) put("b", true)
        if (italic) put("i", true)
        if (strike) put("s", true)
        if (underline) put("u", true)
        if (code) put("code", true)
        if (math) put("math", true)
        script?.let { put("script", it) }
        size?.let { put("size", it) }
        family?.let { put("family", it) }
        colour?.let { put("colour", it) }
        highlight?.let { put("highlight", it) }
        link?.let { put("link", it) }
        image?.let { put("image", it) }
    }

    companion object {
        fun parse(o: JSONObject) = Span(
            text = o.optString("text"),
            bold = o.optBoolean("b"),
            italic = o.optBoolean("i"),
            strike = o.optBoolean("s"),
            underline = o.optBoolean("u"),
            code = o.optBoolean("code"),
            math = o.optBoolean("math"),
            script = o.optNullableString("script"),
            size = if (o.has("size") && !o.isNull("size")) o.optInt("size") else null,
            family = o.optNullableString("family"),
            colour = o.optNullableString("colour"),
            highlight = o.optNullableString("highlight"),
            link = o.optNullableString("link"),
            image = o.optNullableString("image"),
        )

        fun parseList(a: JSONArray?): List<Span> = a.objects().map(::parse)
    }
}

/**
 * One block of a page: a heading, paragraph, list item, quote, code, maths, table, rule or
 * picture. One class for every kind keeps editing simple: [kind] says which fields matter.
 */
data class Block(
    val kind: String,
    val spans: List<Span> = emptyList(),
    val level: Int = 1,
    val ordered: Boolean = false,
    val number: Int = 0,
    val task: Boolean? = null,
    val depth: Int = 0,
    val style: String? = null,
    val lang: String = "",
    val text: String = "",
    val head: List<List<Span>> = emptyList(),
    val rows: List<List<List<Span>>> = emptyList(),
    val alt: String = "",
    val src: String = "",
    val width: Double? = null,
    val height: Double? = null,
    /** A drawing made of ink on the desktop: its picture, and its stroke data and original ink, kept as they came. */
    val svg: String = "",
    val data: String = "",
    val raw: String = "",
    val emoji: List<String> = emptyList(),
    /**
     * Kept by the app, not sent in the block: how the paragraph is set (left, center, right, or a
     * justification strength) and its extra room, both written with page.justify, and the tag
     * at the start of the line (written back into the words as its marker when saved).
     */
    val mark: String? = null,
    val spacing: String? = null,
    val tag: String? = null,
    /** Kept by the app, not sent in the block: a table's widths, borders, cell colours and merges (page.columns). */
    val look: TableLook? = null,
) {
    /** Whether the block is a line of words the page view edits in place (a file's card is not). */
    val isText get() = kind in TEXT_KINDS && !(kind == "paragraph" && spans.firstOrNull()?.image != null && fileCard != null)

    /** The page naming its own ink (`ink.svg`): drawn over the page, not shown as a picture. */
    val isInk get() = kind == "image" && src.trim() == "ink.svg"

    /**
     * A file kept with the page, as its card: a line whose first part is the file's icon and whose
     * words are its name, all linking to the file in the page's folder. Null for any other block.
     */
    val fileCard: FileCard?
        get() {
            if (kind != "paragraph") return null
            val icon = spans.firstOrNull() ?: return null
            // The icon is the file's own (`<file>.svg` or `<file>.png`), not a picture that links elsewhere.
            val file = icon.link?.takeIf { it.startsWith("assets/") && (icon.image == "$it.svg" || icon.image == "$it.png") } ?: return null
            val rest = spans.drop(1)
            if (rest.any { it.image != null || (it.link != file && it.text.isNotBlank()) }) return null
            val name = rest.joinToString("") { it.text }.trim().ifEmpty { file.substringAfterLast('/') }
            return FileCard(file, name, icon.text)
        }

    /** For a printed-out page's picture (`assets/a.pdf.printout-003.png`), the file it was made from. */
    val printoutOf: String? get() = if (kind == "image") PRINTOUT_PAGE.matchEntire(src)?.groupValues?.get(1) else null

    /** The block's words without marks. */
    val plainText: String get() = if (kind in TEXT_KINDS) spans.joinToString("") { it.text } else text

    fun toJson(): JSONObject = JSONObject().apply {
        put("t", kind)
        put("emoji", JSONArray(emoji))
        when (kind) {
            "heading" -> { put("level", level); put("spans", spans.toJsonArray()) }
            "paragraph", "quote" -> put("spans", spans.toJsonArray())
            "item" -> {
                put("ordered", ordered)
                put("number", number)
                put("task", task ?: JSONObject.NULL)
                put("depth", depth)
                put("spans", spans.toJsonArray())
                put("style", style ?: JSONObject.NULL)
            }
            "code" -> { put("lang", lang); put("text", text) }
            "math" -> put("text", text)
            "table" -> {
                put("head", JSONArray(head.map { it.toJsonArray() }))
                put("rows", JSONArray(rows.map { row -> JSONArray(row.map { it.toJsonArray() }) }))
            }
            "image" -> {
                put("alt", alt)
                put("src", src)
                put("width", width ?: JSONObject.NULL)
                put("height", height ?: JSONObject.NULL)
            }
            "drawing" -> {
                put("alt", alt)
                put("svg", svg)
                put("data", data)
                put("raw", raw)
            }
        }
    }

    companion object {
        val TEXT_KINDS = setOf("heading", "paragraph", "item", "quote")

        /** How a printed-out page's picture is named, after the file it shows. */
        private val PRINTOUT_PAGE = Regex("(.+)[.]printout-([0-9]+)[.]png")

        fun paragraph(text: String = "") = Block("paragraph", spans = listOf(Span(text)))

        /**
         * A file's card, as the desktop app writes it: the icon the page keeps for it
         * (`<file>.svg`, with the alt text) and the file's name, both linking to the file.
         */
        fun fileCard(name: String, src: String, alt: String = "") =
            Block("paragraph", spans = listOf(Span(alt, link = src, image = "$src.svg"), Span(" $name", link = src)))

        /** One printed-out page: a picture of it, named for the file and the page's number. */
        fun printoutPage(file: String, page: Int) = Block("image", src = "$file.printout-${page.toString().padStart(3, '0')}.png", alt = "Printout page $page")

        fun parse(o: JSONObject): Block = Block(
            kind = o.optString("t"),
            spans = Span.parseList(o.optJSONArray("spans")),
            level = o.optInt("level", 1),
            ordered = o.optBoolean("ordered"),
            number = o.optInt("number", 0),
            task = if (o.has("task") && !o.isNull("task")) o.optBoolean("task") else null,
            depth = o.optInt("depth", 0),
            style = o.optNullableString("style"),
            lang = o.optString("lang"),
            text = o.optString("text"),
            head = o.optJSONArray("head").arrays().map { Span.parseList(it) },
            rows = o.optJSONArray("rows").arrays().map { row -> row.arrays().map { Span.parseList(it) } },
            alt = o.optString("alt"),
            src = o.optString("src"),
            width = if (o.has("width") && !o.isNull("width")) o.optDouble("width") else null,
            height = if (o.has("height") && !o.isNull("height")) o.optDouble("height") else null,
            svg = o.optString("svg"),
            data = o.optString("data"),
            raw = o.optString("raw"),
            emoji = o.optJSONArray("emoji").strings(),
        )

        fun parseList(a: JSONArray?): List<Block> = a.objects().map(::parse).filter { it.kind.isNotEmpty() }

        fun listToJson(blocks: List<Block>): String = JSONArray(blocks.map { it.toJson() }).toString()
    }
}

/** A file's card on a page: the file (`assets/...`), the name shown under its icon, and its alt text. */
data class FileCard(val src: String, val name: String, val alt: String) {
    /** The file's kind as its card's label: `PDF` for `report.pdf`, empty when it has none. */
    val label: String get() = name.substringAfterLast('.', "").takeIf { it.length in 1..4 && it != name }?.uppercase().orEmpty()

    /** Whether it can be printed out here (the phone draws PDF pages; office files need the desktop). */
    val printable: Boolean get() = src.endsWith(".pdf", ignoreCase = true)
}

/**
 * A box on the page: where it is and how many of the page's blocks, in order, it holds, the
 * group the desktop moves it with (0 for none), and its own paper, colour and least height
 * (null for none), all kept as they came so a save on the phone takes nothing off.
 */
data class PageBox(
    val x: Double,
    val y: Double,
    val width: Double,
    val blocks: Int,
    val background: Boolean,
    val group: Long = 0,
    val paper: String? = null,
    val color: String? = null,
    val minHeight: Double? = null,
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("x", x); put("y", y); put("width", width); put("blocks", blocks); put("background", background); put("group", group)
        paper?.let { put("paper", it) }
        color?.let { put("color", it) }
        minHeight?.let { put("min_height", it) }
    }

    companion object {
        fun parse(o: JSONObject) =
            PageBox(
                o.optDouble("x", 0.0), o.optDouble("y", 0.0), o.optDouble("width", 120.0), o.optInt("blocks"), o.optBoolean("background"), o.optLong("group", 0),
                paper = o.optString("paper").takeIf { o.has("paper") && !o.isNull("paper") && it.isNotEmpty() },
                color = o.optString("color").takeIf { o.has("color") && !o.isNull("color") && it.isNotEmpty() },
                minHeight = if (o.has("min_height") && !o.isNull("min_height")) o.optDouble("min_height") else null,
            )
    }
}

/** A page as opened: its blocks, its boxes and the text it had, for the save's check. */
data class PageDoc(
    val path: String,
    val format: String,
    val title: String,
    val hasTitle: Boolean,
    val readOnly: Boolean,
    val editable: Boolean,
    val dir: String?,
    val body: String,
    val blocks: List<Block>,
    val boxes: List<PageBox>?,
    val boxesInText: Boolean,
) {
    companion object {
        fun parse(path: String, json: String): PageDoc {
            val o = JSONObject(json)
            return PageDoc(
                path = path,
                format = o.optString("format", "html"),
                title = o.optString("title"),
                hasTitle = o.optBoolean("hasTitle"),
                readOnly = o.optBoolean("readOnly"),
                editable = o.optBoolean("editable"),
                dir = o.optNullableString("dir"),
                body = o.optString("body"),
                blocks = Block.parseList(o.optJSONArray("blocks")),
                boxes = o.optJSONArray("boxes")?.objects()?.map(PageBox::parse),
                boxesInText = o.optBoolean("boxesInText"),
            )
        }
    }
}

/** A search hit (`search.query`). */
data class SearchHit(val path: String, val title: String, val snippet: String) {
    companion object {
        fun parseList(json: String): List<SearchHit> = runCatching {
            JSONArray(json).objects().map { SearchHit(it.optString("path"), it.optString("title"), it.optString("snippet")) }
        }.getOrDefault(emptyList())
    }
}

internal fun JSONObject.optNullableString(key: String): String? = if (has(key) && !isNull(key)) optString(key) else null

internal fun JSONArray?.objects(): List<JSONObject> =
    if (this == null) emptyList() else (0 until length()).mapNotNull { optJSONObject(it) }

internal fun JSONArray?.arrays(): List<JSONArray> =
    if (this == null) emptyList() else (0 until length()).mapNotNull { optJSONArray(it) }

internal fun JSONArray?.strings(): List<String> =
    if (this == null) emptyList() else (0 until length()).mapNotNull { if (isNull(it)) null else optString(it) }

internal fun List<Span>.toJsonArray(): JSONArray = JSONArray(map { it.toJson() })
