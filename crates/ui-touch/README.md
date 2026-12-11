# crates/ui-touch (placeholder)

POC placeholder on `poc/one-repo-separate-uis`. Not a decision.
Do not merge to main. See `poc/README.md` and the RFC in
`docs/rfc/architecture/0001-one-repo-separate-uis.md`.

Desktop touch UI. egui: large targets, gestures, no hover.
For Chromebooks and Windows tablets. Depends on `crates/core`.

Hello world, Rust pseudocode, not compiled:

```rust
// fn show(ctx: &egui::Context, core: &core::Notebook) {
//     // big tap targets, no hover states
//     egui::CentralPanel::default().show(ctx, |ui| ui.label("hello, touch"));
// }
```


-- The NoteCraft team
