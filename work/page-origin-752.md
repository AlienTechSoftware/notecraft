# Page Origin and Coordinates Design (Issue #752)

## Overview
Page coordinate system design for NoteCraft, addressing:
1. How page origin is defined and positioned in the viewport
2. Empty area handling in pages (related to #749)
3. RTL/LTR alignment consistency

## Current State
- Pages have a `centre_page` preference (default: false after my change)
- RTL pages should align to right edge, LTR to left edge  
- Sheets with paper size stay centred as "sheet on a desk"
- Wide windows with no paper size: page can be centred or edge-aligned
- Empty areas exist below content in containers.rs

## Design Principles

### 1. Page Origin Coordinate System
- **Canvas origin**: Top-left of infinite canvas (0,0)
- **Page origin**: Position of page content relative to canvas
- **Viewport origin**: What's currently visible in the window
- **Body origin**: Where page content starts within page bounds

### 2. Empty Area (#749) Behavior
- Empty area below content should be clickable for adding new content
- Should respect RTL/LTR direction for where "empty" is relative
- Should maintain parity between HTML and CMGFM formats
- Should handle pages with minimal content gracefully

### 3. RTL/LTR Consistency
- RTL pages: origin at right edge, content flows leftward
- LTR pages: origin at left edge, content flows rightward
- Mixed-direction pages: use page's declared direction

## Proposed Implementation

### A. Page Origin Calculation
```rust
fn calculate_page_origin(
    available_width: f32,
    page_column: f32,  // column width for this page
    sheet: Option<Sheet>,
    page_prefs: &PagePrefs,
    is_rtl: bool
) -> (f32, f32) {
    if let Some(sheet) = sheet.filter(|s| s.size.x <= available_width) {
        // Centred sheet
        ((available_width - sheet.size.x) / 2.0, sheet.margins[0])
    } else if page_prefs.centre_page {
        // Centred column
        ((available_width - page_column) / 2.0, 0.0)
    } else {
        // Edge-aligned
        if is_rtl {
            (available_width - page_column - PAGE_EDGE_PADDING, 0.0)
        } else {
            (PAGE_EDGE_PADDING, 0.0)
        }
    }
}
```

### B. Empty Area Handling
1. **Detect empty area**: Calculate space below last content block
2. **Make interactive**: Allocate rect with Sense::hover() and Sense::click()
3. **Context-aware**: Show different cursor/options based on position
4. **Direction-aware**: For RTL, empty area might be on left side

### C. Test Strategy
1. Visual regression tests for RTL/LTR pages
2. Click tests for empty area functionality
3. Cross-format parity checks (HTML vs CMGFM)
4. Responsive layout tests at different window widths

## Integration Points
- `crates/ui-egui/src/app.rs`: Page layout and origin calculation
- `crates/ui-egui/src/containers.rs`: Empty area detection and interaction
- `crates/ui-egui/src/bidi.rs`: RTL/LTR direction detection
- `crates/theme.rs`: Visual styling for empty areas

## Questions for Review
1. Should empty area be theme-aware (different visual treatment)?
2. How should empty area interact with page background images?
3. Should there be a minimum empty area height?
4. How does this interact with infinite canvas scrolling?