# crates/ui-desktop (placeholder)

POC placeholder on `poc/one-repo-separate-uis`. Not a decision.
Do not merge to main. See `poc/README.md` and the RFC in
`docs/rfc/architecture/0001-one-repo-separate-uis.md`.

Desktop pointer UI. egui: hover, keyboard, right click, dense layout.
Depends on `crates/core`. The web demo is this UI compiled to WASM.

Hello world, Rust pseudocode, not compiled:

```rust
// fn show(ctx: &egui::Context, core: &core::Notebook) {
//     egui::CentralPanel::default().show(ctx, |ui| ui.label("hello, desktop"));
// }
```


-- The NoteCraft team
