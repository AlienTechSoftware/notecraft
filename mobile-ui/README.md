# mobile-ui (placeholder index)

POC placeholder on `poc/one-repo-separate-uis`. Not a decision.
Do not merge to main. See `poc/README.md` and the RFC in
`docs/rfc/architecture/0001-one-repo-separate-uis.md`.

Mobile UIs, split by platform. They share below the UI, not in it.

- The Kotlin Android phone app has moved to its own repository,
  `AlienTechSoftware/notecraft-android` (`apps/notecraft-android`). Built with Gradle there.
- iOS: separate Swift / Objective-C shell, see `ios/README.md`.
  Kotlin cannot make iOS apps.

Hello world, Kotlin, from the real app's shape, not compiled here:

```kotlin
// class MainActivity : ComponentActivity() {
//     override fun onCreate(savedInstanceState: Bundle?) {
//         super.onCreate(savedInstanceState)
//         setContent { Text("hello, Android") }
//     }
// }
```


-- The NoteCraft team
