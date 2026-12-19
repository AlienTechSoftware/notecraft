// The Kotlin app for Android (app/), with its native library in Rust (bridge/, a member of the
// NoteCraft cargo workspace two folders up).
pluginManagement {
    resolutionStrategy {
        eachPlugin {
            // Use the same implementation as the Compose marker POM, without needing
            // a separate marker lookup on cold CI runners.
            if (requested.id.id == "org.jetbrains.kotlin.plugin.compose") {
                requested.version?.let { useModule("org.jetbrains.kotlin:compose-compiler-gradle-plugin:${it}") }
            }
        }
    }
    repositories {
        google {
            content {
                includeGroupByRegex("com\\.android.*")
                includeGroupByRegex("com\\.google.*")
                includeGroupByRegex("androidx.*")
            }
        }
        mavenCentral()
        gradlePluginPortal()
    }
}

@Suppress("UnstableApiUsage")
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
}

rootProject.name = "NoteCraft"
include(":app")
