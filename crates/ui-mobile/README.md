# crates/ui-mobile (placeholder)

POC placeholder on `poc/one-repo-separate-uis`. Not a decision.
Do not merge to main. See `poc/README.md` and the RFC in
`docs/rfc/architecture/0001-one-repo-separate-uis.md`.

Shared mobile logic and the bridge contract, if any.
No Android-only or iOS-only UI in here.
Android reaches it from Kotlin, iOS from Swift / Objective-C.
Depends on `crates/core`; the bridge is the seam and stays thin.

Hello world, Rust pseudocode, not compiled:

```rust
// pub fn hello() -> &'static str { "hello, mobile" }
// // exposed to Kotlin and Swift through the bridge, nothing more
```


-- The NoteCraft team
