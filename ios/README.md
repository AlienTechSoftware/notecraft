# ios (placeholder)

POC placeholder on `poc/one-repo-separate-uis`. Not a decision.
Do not merge to main. See `poc/README.md` and the RFC in
`docs/rfc/architecture/0001-one-repo-separate-uis.md`.

iOS shell. Swift / Objective-C, built with Xcode.
Kotlin cannot make iOS apps, so iOS is its own UI shell.
It shares core, notebook format, and any agreed mobile logic
through `crates/ui-mobile` and the bridge contract.

Hello world, Swift, not compiled:

```swift
import SwiftUI

struct ContentView: View {
    var body: some View { Text("hello, iOS") }
}
```

Objective-C remains available for platform glue where Swift cannot reach.


-- The NoteCraft team
