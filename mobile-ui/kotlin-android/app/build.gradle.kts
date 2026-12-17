import java.time.LocalDateTime
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import javax.inject.Inject
import org.gradle.process.ExecOperations

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

// The Rust half of the app is the `notecraft-android-bridge` crate (bridge/), a member of
// the NoteCraft cargo workspace two folders above this Gradle project (mobile-ui/kotlin-android).
val cargoWorkspaceDir: File = rootDir.parentFile.parentFile
// The shared assets checkout (cargo xtask assets-fetch); NOTECRAFT_ASSETS points at another one.
val sharedAssetsDir: File = System.getenv("NOTECRAFT_ASSETS")?.takeIf { it.isNotEmpty() }?.let(::File) ?: File(cargoWorkspaceDir, ".notecraft-assets")
val rustAbis: List<String> =
    providers.gradleProperty("notecraft.abis").getOrElse("arm64-v8a,x86_64").split(',').map { it.trim() }.filter { it.isNotEmpty() }
val minApi = 26

// The version lives only in [workspace.package] of the workspace's Cargo.toml (AGENTS.md,
// Versions), and the version code follows from it as for the other Android build
// (android/build.sh): MAJOR, MINOR and PATCH in three digits each, a pre-release tag not counted.
val appVersion: String = run {
    val toml = File(cargoWorkspaceDir, "Cargo.toml").readText().replace("\r", "")
    val section = toml.substringAfter("[workspace.package]", "").substringBefore("\n[")
    requireNotNull(Regex("""(?m)^version = "([^"]+)"""").find(section)?.groupValues?.get(1)) {
        "could not read the workspace version from ${File(cargoWorkspaceDir, "Cargo.toml")}"
    }
}
val appVersionCode: Int = run {
    val (major, minor, patch) = appVersion.substringBefore('-').split('.').map { it.toIntOrNull() ?: 0 }.plus(listOf(0, 0, 0)).take(3)
    val code = major * 1_000_000 + minor * 1_000 + patch
    require(code > 0) { "version $appVersion gives no Android version code" }
    code
}

// The release key, when the build is given one: the same variables as android/build.sh, so the
// repository's one Android key signs both builds. Without one a release build is signed with
// the debug key: it installs, but it cannot update a published release.
val releaseKeystore: String? = providers.environmentVariable("ANDROID_KEYSTORE").orNull?.takeIf { it.isNotBlank() }

/** rustup's `cargo` (Android Studio may not see rustup's PATH), else `cargo` from PATH; `CARGO` overrides. */
val cargoExecutable: String = run {
    val exe = if (System.getProperty("os.name").lowercase().startsWith("windows")) "cargo.exe" else "cargo"
    val rustup = File(System.getProperty("user.home"), ".cargo/bin/$exe")
    providers.environmentVariable("CARGO").orNull ?: if (rustup.isFile) rustup.absolutePath else exe
}

/** Builds `libnotecraft_bridge.so` (release profile) for each ABI with cargo-ndk. */
abstract class CargoNdkBuild : DefaultTask() {
    @get:Inject abstract val execOperations: ExecOperations
    @get:Input abstract val cargo: Property<String>
    @get:Input abstract val workspaceDir: Property<String>
    @get:Input abstract val ndkDir: Property<String>
    @get:Input abstract val abis: ListProperty<String>
    @get:Input abstract val apiLevel: Property<Int>
    @get:OutputDirectory abstract val outputDir: DirectoryProperty

    @TaskAction
    fun build() {
        val targets = abis.get().flatMap { listOf("-t", it) }
        val out = outputDir.get().asFile.absolutePath
        // Reproducible: the library must not hold the paths it was built in (panic locations name
        // source files). Encoded flags (0x1f-separated) survive spaces in the paths.
        val cargoHome = System.getenv("CARGO_HOME")?.takeIf { it.isNotBlank() } ?: File(System.getProperty("user.home"), ".cargo").absolutePath
        val remap = listOf(
            "--remap-path-prefix=${File(workspaceDir.get()).absolutePath}=/notecraft",
            "--remap-path-prefix=$cargoHome=/cargo",
        )
        execOperations.exec {
            workingDir(workspaceDir.get())
            environment("ANDROID_NDK_HOME", ndkDir.get())
            environment("CARGO_ENCODED_RUSTFLAGS", remap.joinToString("\u001f"))
            commandLine(
                listOf(cargo.get(), "ndk") + targets +
                    listOf("--platform", apiLevel.get().toString(), "-o", out, "build", "--release", "-p", "notecraft-android-bridge", "--lib"),
            )
        }
        // cargo-ndk copies every shared library cargo left behind; the bridge links its
        // dependencies statically, so only it ships.
        File(out).walk().filter { it.isFile && it.name != "libnotecraft_bridge.so" }.forEach { it.delete() }
    }
}

/** Generates the Kotlin bindings from the library cargo built (UniFFI library mode). */
abstract class UniffiBindgen : DefaultTask() {
    @get:Inject abstract val execOperations: ExecOperations
    @get:Input abstract val cargo: Property<String>
    @get:Input abstract val workspaceDir: Property<String>
    @get:InputFile @get:PathSensitive(PathSensitivity.NONE) abstract val library: RegularFileProperty
    @get:OutputDirectory abstract val outputDir: DirectoryProperty

    @TaskAction
    fun generate() {
        val out = outputDir.get().asFile
        out.deleteRecursively()
        out.mkdirs()
        execOperations.exec {
            workingDir(workspaceDir.get())
            commandLine(
                cargo.get(), "run", "--quiet", "-p", "notecraft-android-bindgen", "--",
                "generate", library.get().asFile.absolutePath, "--language", "kotlin", "--out-dir", out.absolutePath, "--no-format",
            )
        }
    }
}

/**
 * The Welcome notebook asset: both generated editions (docs/demo/DemoNotebook/html and cmgfm)
 * in one zip, `welcome-to-notecraft.zip`, the same asset android/build.sh packs for the egui
 * shell. Entries are sorted and dated alike, so the same notebook packs to the same bytes.
 */
abstract class WelcomeAsset : DefaultTask() {
    @get:InputDirectory @get:PathSensitive(PathSensitivity.RELATIVE) abstract val demoDir: DirectoryProperty
    @get:OutputDirectory abstract val outputDir: DirectoryProperty

    @TaskAction
    fun pack() {
        val out = outputDir.get().asFile
        out.deleteRecursively()
        out.mkdirs()
        val demo = demoDir.get().asFile
        // A local date and time, stored as written: ZipEntry.time would go through the build
        // machine's time zone, so the same notebook would pack to different bytes elsewhere.
        val fixedTime = LocalDateTime.of(2026, 1, 1, 0, 0)
        ZipOutputStream(File(out, "welcome-to-notecraft.zip").outputStream().buffered()).use { zip ->
            for (edition in listOf("html", "cmgfm")) {
                val base = File(demo, edition)
                check(base.isDirectory) { "missing $base: run cargo xtask demo" }
                base.walkTopDown().filter { it.isFile }.sortedBy { it.relativeTo(demo).invariantSeparatorsPath }.forEach { file ->
                    val entry = ZipEntry(file.relativeTo(demo).invariantSeparatorsPath)
                    entry.timeLocal = fixedTime
                    zip.putNextEntry(entry)
                    file.inputStream().use { it.copyTo(zip) }
                    zip.closeEntry()
                }
            }
        }
    }
}

/** Files from NoteCraft's `assets/` the app ships, copied at build time rather than duplicated. */
abstract class NoteCraftResources : DefaultTask() {
    @get:InputFiles @get:PathSensitive(PathSensitivity.NAME_ONLY) abstract val files: ConfigurableFileCollection
    @get:Input abstract val targets: MapProperty<String, String>
    @get:OutputDirectory abstract val outputDir: DirectoryProperty

    @TaskAction
    fun copy() {
        val out = outputDir.get().asFile
        out.deleteRecursively()
        for (file in files) {
            val target = targets.get()[file.name] ?: continue
            file.copyTo(File(out, target), overwrite = true)
        }
    }
}

android {
    namespace = "com.alientechsoftware.notecraft"
    compileSdk = 37
    ndkVersion = "29.0.14206865"

    defaultConfig {
        applicationId = "com.alientechsoftware.notecraft"
        minSdk = minApi
        targetSdk = 36
        versionCode = appVersionCode
        versionName = appVersion
        ndk { abiFilters.addAll(rustAbis) }
    }

    signingConfigs {
        if (releaseKeystore != null) {
            create("release") {
                storeFile = file(releaseKeystore)
                storePassword = providers.environmentVariable("ANDROID_KEYSTORE_PASSWORD").orNull
                keyAlias = providers.environmentVariable("ANDROID_KEY_ALIAS").orNull
                keyPassword = providers.environmentVariable("ANDROID_KEY_PASSWORD").orNull
                    ?: providers.environmentVariable("ANDROID_KEYSTORE_PASSWORD").orNull
            }
        }
    }

    buildTypes {
        debug {
            applicationIdSuffix = ".debug"
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("release") ?: signingConfigs.getByName("debug")
            // reproducible builds: no record of the checkout in the APK
            vcsInfo { include = false }
        }
    }
    dependenciesInfo {
        includeInApk = false
        includeInBundle = false
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures {
        compose = true
        buildConfig = true
    }
}

androidComponents {
    onVariants { variant ->
        val name = variant.name.replaceFirstChar { it.uppercase() }
        val cargoBuild = tasks.register<CargoNdkBuild>("cargoBuild$name") {
            group = "rust"
            description = "Builds libnotecraft_bridge.so for $rustAbis"
            cargo.set(cargoExecutable)
            workspaceDir.set(cargoWorkspaceDir.absolutePath)
            ndkDir.set(androidComponents.sdkComponents.ndkDirectory.map { it.asFile.absolutePath })
            abis.set(rustAbis)
            apiLevel.set(minApi)
            // cargo knows what changed
            outputs.upToDateWhen { false }
        }
        val bindgen = tasks.register<UniffiBindgen>("uniffiBindgen$name") {
            group = "rust"
            description = "Generates the Kotlin bindings of libnotecraft_bridge.so"
            cargo.set(cargoExecutable)
            workspaceDir.set(cargoWorkspaceDir.absolutePath)
            library.set(cargoBuild.flatMap { it.outputDir.file("${rustAbis.first()}/libnotecraft_bridge.so") })
        }
        val welcome = tasks.register<WelcomeAsset>("welcomeAsset$name") {
            demoDir.set(File(cargoWorkspaceDir, "docs/demo/DemoNotebook"))
        }
        val res = tasks.register<NoteCraftResources>("noteCraftResources$name") {
            // the app icon, as android/build.sh gives the egui build
            val map = mapOf("shared/brand/notecraft-256.png" to "mipmap-xxxhdpi/ic_launcher.png")
            files.from(map.keys.map { File(sharedAssetsDir, it) })
            targets.set(map.mapKeys { (k, _) -> k.substringAfterLast('/') })
        }
        val mathFonts = tasks.register<NoteCraftResources>("mathFonts$name") {
            // the KaTeX faces equations are drawn in (OFL, listed in ATTRIBUTION.md), as the desktop draws them
            val faces = File(sharedAssetsDir, "shared/fonts/katex").listFiles { f -> f.name.endsWith(".ttf") }.orEmpty().sortedBy { it.name }
            files.from(faces)
            targets.set(faces.associate { it.name to "katex/${it.name}" })
        }
        variant.sources.jniLibs?.addGeneratedSourceDirectory(cargoBuild, CargoNdkBuild::outputDir)
        variant.sources.java?.addGeneratedSourceDirectory(bindgen, UniffiBindgen::outputDir)
        variant.sources.assets?.addGeneratedSourceDirectory(welcome, WelcomeAsset::outputDir)
        variant.sources.assets?.addGeneratedSourceDirectory(mathFonts, NoteCraftResources::outputDir)
        variant.sources.res?.addGeneratedSourceDirectory(res, NoteCraftResources::outputDir)
    }
}

// reproducible builds: no baseline profile in the APK (its bytes vary from one build to the next)
tasks.configureEach {
    if (name.contains("ArtProfile")) enabled = false
}

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.ui.graphics)
    implementation(libs.androidx.compose.material3)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.jna) { artifact { type = "aar" } }
    testImplementation(libs.junit)
    testImplementation(libs.org.json)
}
