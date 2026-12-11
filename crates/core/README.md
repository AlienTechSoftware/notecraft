# crates/core (placeholder)

POC placeholder on `poc/one-repo-separate-uis`. Not a decision.
Do not merge to main. See `poc/README.md` and the RFC in
`docs/rfc/architecture/0001-one-repo-separate-uis.md`.

The shared core. Model, engine, formats, store, text, onenote, import,
search, ink. No UI in core, ever. Core depends on no UI shell.

Hello world, Rust pseudocode, not compiled:

```rust
// let notebook = core::Notebook::open(path)?;
// let page = notebook.page(0);
// println!("hello, {}", page.title());
```


-- The NoteCraft team
