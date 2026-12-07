# RFC 0002: Page Origin Coordinates and Empty Area Behavior

| Field | Value |
|---|---|
| RFC | 0002 |
| Title | Page Origin Coordinates and Empty Area Behavior |
| Status | Draft |
| Created | 2026-12-07 |
| Owner | Agent-2 (AG2) for issues #749, #752 |
| Affects | `crates/ui-egui/src/app.rs`, `crates/ui-egui/src/containers.rs`, `crates/ui-egui/src/bidi.rs`, `crates/ui-egui/tests/ui.rs` |
| Related | Issue #749 (empty area), Issue #752 (page coordinates), `docs/page-model.md`, `SKILLS/nc-uiux-bidi/SKILL.md` |

---

## 1. Summary

This RFC defines the coordinate system for page positioning and the behavior of empty areas on pages, addressing two interrelated issues:

1. **Page origin and coordinate system** (#752): How pages are positioned in the viewport, respecting RTL/LTR directionality, sheet margins, and user preferences.
2. **Empty area behavior** (#749): How empty space below page content should behave, particularly for adding new content and interacting with page background images.

The RFC establishes a consistent model for page layout that works with NoteCraft's infinite canvas scrolling and cross-platform requirements.

## 2. Current State Analysis

### 2.1 Page Positioning
- Pages have a `centre_page` preference (default: `false` after recent change)
- RTL pages should align to right edge, LTR pages to left edge
- Sheets with paper size remain centred as "sheet on a desk"
- Empty area handling exists only when `boxes.is_empty()` in `containers.rs`
- Title area exists above page content but coordinate relationship unclear

### 2.2 Empty Area Implementation
```rust
// In containers.rs lines 525-544
if boxes.is_empty() {
    let empty_area = Rect::from_min_size(area.min, vec2(area.width(), area.height().max(260.0)));
    ui.allocate_rect(empty_area, Sense::hover());
    // ... click handling for creating first box
}
```
- Currently only handles pages with no containers
- Not RTL/LTR aware
- Minimum height: 260.0 screen points
- No consideration for page background images

## 3. Proposed Model

### 3.1 Page Coordinate System Hierarchy

```
Canvas (infinite)
  ├── Viewport (visible area)
  │     └── Page Bounds (content area)
  │           ├── Title Area (fixed height)
  │           ├── Content Origin (page coordinate 0,0)
  │           │     ├── Sheet Margins (if paper size)
  │           │     └── Content Area
  │           └── Empty Area (below content)
```

### 3.2 Key Definitions

**Page Origin (0,0):**
- The starting point for page content
- For LTR: left edge of content column
- For RTL: right edge of content column
- Positioned at Y coordinate below title area

**Title Area:**
- Fixed height area at top of page bounds
- Shows page title ("Untitled page" for untitled pages)
- Clicking here places caret in title
- Exists even for untitled pages (mimicking OneNote)

**Empty Area:**
- Space below the last content block
- Interactive: can be clicked to add new content
- Respects RTL/LTR directionality
- Minimum height ensures usability
- May contain page background images

### 3.3 Page Origin Calculation Rules

```rust
fn calculate_page_origin(
    available_width: f32,      // viewport width
    page_column: f32,         // column width for this page
    sheet: Option<Sheet>,     // paper size if any
    page_prefs: &PagePrefs,   // user preferences
    is_rtl: bool,            // page direction
    title_height: f32        // height of title area
) -> (f32, f32) {
    // X coordinate
    let x = if let Some(sheet) = sheet.filter(|s| s.size.x <= available_width) {
        // Centred sheet
        (available_width - sheet.size.x) / 2.0 + sheet.margins[3]
    } else if page_prefs.centre_page {
        // Centred column
        (available_width - page_column) / 2.0
    } else {
        // Edge-aligned
        if is_rtl {
            available_width - page_column - PAGE_EDGE_PADDING
        } else {
            PAGE_EDGE_PADDING
        }
    };
    
    // Y coordinate: below title area
    let y = title_height;
    
    (x, y)
}
```

### 3.4 Empty Area Behavior Rules

1. **Minimum Height:** 260 screen points (current) or 4 lines of text
2. **Interaction:**
   - Hover shows text cursor
   - Click creates new container at click position
   - Respects RTL/LTR: empty area is on "trailing" side of content
3. **Background Images:** Empty area shows page background images
4. **Title Area:** Separate from empty area; clicking title area edits title

### 3.5 RTL/LTR Considerations

**LTR Page:**
- Origin at left edge
- Empty area to right and below content
- Content flows left-to-right

**RTL Page:**
- Origin at right edge  
- Empty area to left and below content
- Content flows right-to-left

## 4. Integration with Existing Systems

### 4.1 Infinite Canvas Scrolling
- Page origin moves with canvas panning
- Empty area extends downward infinitely
- Title area stays fixed relative to viewport

### 4.2 Page Background Images
- Background images fill entire page bounds
- Empty area shows background images
- Click interaction works over background images

### 4.3 Untitled Pages
- Title area shows "Untitled page" 
- Clicking title area places caret in title
- Mimics OneNote's untitled page experience

## 5. Implementation Plan

### Phase 1: RFC and Documentation
1. Create this RFC ✓
2. Update `docs/page-model.md` with coordinate system
3. Create visual diagrams showing coordinate relationships

### Phase 2: Page Origin Implementation
1. Refactor `app.rs` page layout calculation
2. Add title area height calculation
3. Implement RTL-aware origin positioning
4. Add tests for origin positioning

### Phase 3: Empty Area Enhancement
1. Extend empty area handling beyond `boxes.is_empty()` case
2. Make empty area RTL/LTR aware
3. Integrate with page background images
4. Add minimum height configuration

### Phase 4: Title Area Integration
1. Implement click-to-edit title in title area
2. Ensure "Untitled page" behavior matches OneNote
3. Add visual feedback for title editing

## 6. Testing Requirements

### Visual Tests
1. RTL/LTR page positioning at different window widths
2. Empty area interaction with background images
3. Title area behavior for untitled pages

### Functional Tests
1. Click in empty area creates container at correct position
2. RTL pages have empty area on correct side
3. Title area click places caret in title
4. Page origin respects `centre_page` preference

### Cross-format Tests
1. HTML and CMGFM pages behave identically
2. Round-trip preservation of page layout

## 7. Open Questions

1. **Minimum Empty Area Height:** Should this be configurable or theme-dependent?
2. **Background Image Interaction:** Should certain background images disable empty area interaction?
3. **Title Area Height:** Should title area height be configurable or responsive to font size?
4. **Edge Cases:** How should empty area behave on pages with only background images?

## 8. Success Criteria

1. Pages position correctly according to RTL/LTR direction
2. Empty area is interactive and usable for adding content
3. Title area provides OneNote-like untitled page experience
4. Implementation passes all existing tests
5. Cross-format parity maintained
6. Performance not degraded for infinite canvas scrolling

## 9. References

- Issue #749: Empty area in the page
- Issue #752: Page coordinates and origin design  
- `docs/page-model.md`: Page model documentation
- `SKILLS/nc-uiux-bidi/SKILL.md`: RTL/LTR implementation guidance
- OneNote behavior for untitled pages