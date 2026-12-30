// Swiftly for Android phones. Mirrors Sources/Shared + Sources/iOS.
plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

// **Signing for the Play Store.** The key lives outside all repos (`~/.swiftly-android/swiftly-upload.jks`),
// the password **in the macOS keychain** (entry `swiftly-android-signatur`), never in a file or the
// repo. The keychain is queried only for release builds; debug builds never need either.
fun swiftlyBuildNumber(): Int {
    val yml = file("../../project.yml")
    if (!yml.exists()) return 1
    return Regex("""^\s*CURRENT_PROJECT_VERSION:\s*"?(\d+)"?""", RegexOption.MULTILINE).find(yml.readText())?.groupValues?.get(1)?.toInt() ?: 1
}
val uploadKey = file(System.getProperty("user.home") + "/.swiftly-android/swiftly-upload.jks")
val releaseBuild = gradle.startParameter.taskNames.any { it.contains("Release", ignoreCase = true) }
val signingPassword: String? = if (releaseBuild && uploadKey.exists()) runCatching {
    providers.exec { commandLine("security", "find-generic-password", "-s", "swiftly-android-signatur", "-w") }
        .standardOutput.asText.get().trim().ifEmpty { null }
}.getOrNull() else null

android {
    namespace = "de.paulherter.swiftly"
    testOptions {
        // Compose UI checks on the JVM (Robolectric): they render a screen from the core's state and read the visible text.
        unitTests.isIncludeAndroidResources = true
        // JVM tests that load the core through JNA find the host library of the flavor under test (same as :rustcore).
        unitTests.all {
            val flavor = if (it.name.contains("Play")) "play" else "direct"
            it.systemProperty("jna.library.path", rootProject.layout.projectDirectory.dir("../build/android-core/$flavor/host").asFile.absolutePath)
            // The core's objects are freed through `android.system.SystemCleaner`, whose Robolectric copy reaches into a JDK package that is closed by default.
            it.jvmArgs("--add-exports=java.base/jdk.internal.ref=ALL-UNNAMED")
            // No expectation depends on the machine: the test JVM is English (US) and UTC, a test that wants another language asks the core.
            it.systemProperty("user.language", "en"); it.systemProperty("user.country", "US"); it.systemProperty("user.timezone", "UTC")
            // One process per test class. The core library keeps one set of callbacks per process, and Robolectric loads the bindings again in
            // class loaders of its own: the loader that came last took the callbacks of a plain test ("not enough bytes remaining in buffer").
            it.setForkEvery(1); it.maxParallelForks = (Runtime.getRuntime().availableProcessors() / 4).coerceIn(1, 6)
        }
    }
    signingConfigs {
        if (signingPassword != null) create("play") {
            storeFile = uploadKey
            storePassword = signingPassword
            keyAlias = "swiftly-upload"
            keyPassword = signingPassword
        }
    }
    buildTypes {
        getByName("release") {
            if (signingPassword != null) signingConfig = signingConfigs.getByName("play")
            // R8 on (shrinks code and resources); `-PnoR8=true` turns it off again for a quick comparison or a bisect.
            val r8 = findProperty("noR8") != "true"
            isMinifyEnabled = r8
            isShrinkResources = r8
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
        // **Frame measurement build** (`Werkzeuge/android-frames.sh`): the release build (R8, baseline profile) signed with the debug key
        // and profileable, so `dumpsys gfxinfo` and the profile compile see what a store build does. Never uploaded.
        create("benchmark") {
            initWith(getByName("release"))
            signingConfig = signingConfigs.getByName("debug")
            matchingFallbacks += listOf("release")
        }
    }
    // **Two ways to say thanks, two builds**, same applicationId,
    // same versionCode:
    // - `play`: Google Play and its Play-signed APK. Tips through Play Billing; no link to the
    //   website, no supporter key, and nothing of either in the binary.
    // - `direct`: the APK on GitHub signed with the upload key (`Werkzeuge/sideload-apk.sh`). No
    //   Billing library and no BILLING permission; "Support on the website" and the supporter key.
    // Flavor code lives in `src/play` and `src/direct`; `Werkzeuge/store-guard-android.py` proves
    // that the play build carries none of the direct-only strings.
    flavorDimensions += "distribution"
    productFlavors {
        create("play") { dimension = "distribution" }
        create("direct") { dimension = "distribution" }
    }
    compileSdk { version = release(37) { minorApiLevel = 1 } }
    defaultConfig {
        applicationId = "de.paulherter.swiftly"
        // **Preview build for a test phone** (`-Pvorschau=true`, `Werkzeuge/android-handy-apk.sh`): own applicationId and
        // label, so it installs next to the Play version and never touches its login or downloads. Same build types (R8).
        val vorschau = findProperty("vorschau") == "true"
        if (vorschau) applicationIdSuffix = ".vorschau"
        manifestPlaceholders["appLabel"] = if (vorschau) "Swiftly Vorschau" else "Swiftly Player"
        minSdk = 28
        targetSdk = 36
        // `versionCode` only rises (Google Play) and is never shown; bump it with `Werkzeuge/bump-version.sh`.
        versionCode = 59
        versionName = "1.2.0"
        // The number people see: "Build N" = CURRENT_PROJECT_VERSION in project.yml, which restarts at 1 for every new
        // version (same as the Apple apps and the desktop apps).
        buildConfigField("int", "BUILD_NUMBER", swiftlyBuildNumber().toString())
        // **Switch-to-Play-Store build for the current beta testers** (`-PbetaRedirect=true`, never set
        // permanently): the app shows only a notice page (`BetaRedirectPage`). Off by default.
        buildConfigField("boolean", "BETA_REDIRECT", (findProperty("betaRedirect") == "true").toString())
        // **Only the ABIs the Swift core is built for** (`core/build.gradle`); on any other the app
        // crashed at startup. libVLC shipped four ABIs, x86 never worked.
        // armeabi-v7a for TVs with 32-bit Android: without it the app was invisible in the store there.
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a") + (findProperty("extraAbi")?.toString()?.split(",").orEmpty()) }
        // -PonlyAbi=x86_64: dev/emulator builds package that one ABI only (Werkzeuge/android-build-linux.sh, ONLY_ABI); release and bundle never pass it.
        findProperty("onlyAbi")?.toString()?.split(",")?.let { only -> ndk { abiFilters.clear(); abiFilters += only } }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    // `buildConfig` for the version line: it reads `versionName` and `versionCode` from here
    // instead of maintaining them a second time by hand.
    buildFeatures { compose = true; buildConfig = true }
    packaging {
        jniLibs {
            useLegacyPackaging = false
            // **`libc++_shared.so` twice:** from the core (NDK r27, for the Swift runtime) and from the FFmpeg
            // module; the first wins, and the Swift runtime needs the newer one.
            pickFirsts += "lib/**/libc++_shared.so"
        }
    }
}

dependencies {
    // The Rust core and its Kotlin hosts; the Swift core above stays until the last screen group has moved.
    implementation(project(":rustcore"))
    implementation(project(":shared"))
    implementation(project(":design"))
    implementation(libs.coil.compose)
    implementation(libs.coil.network.okhttp)
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.lifecycle.runtime.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.ui)
    implementation(libs.androidx.foundation)
    implementation(libs.androidx.material3)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.androidx.media3.exoplayer)
    implementation(libs.androidx.media3.exoplayer.hls)
    // The player's own requests follow the app's rule for redirects (`PlayerSources`).
    implementation(libs.androidx.media3.datasource.okhttp)
    implementation(libs.androidx.media3.ui)
    implementation(project(":ffmpeg"))
    implementation(libs.zxing.core)
    implementation(libs.play.review.ktx)
    implementation(libs.androidx.tvprovider)
    implementation(libs.androidx.browser)
    // Installs the baseline profile (`src/main/baseline-prof.txt`) on the first start; JankStats logs jank per screen (`SwiftlyJank`).
    implementation(libs.androidx.profileinstaller)
    implementation(libs.androidx.metrics.performance)
    // Only the play flavor: the direct build must not even declare the BILLING permission
    // (the library's manifest adds it).
    "playImplementation"(libs.billing)
    // Play Services pulls androidx.fragment 1.1.0 into the Play flavor; the release lint check for `registerForActivityResult`
    // (InvalidFragmentVersionForActivityResult) rejects anything below 1.3.0. Lottie used to bring a newer one in; this keeps it explicit.
    constraints { implementation("androidx.fragment:fragment:1.5.4") { because("lint needs fragment 1.3.0 or newer for the ActivityResult API") } }
    // Only for the JVM tests (`StreamNextLeaderTest`).
    testImplementation("junit:junit:4.13.2")
    // The real `org.json` (the Android stub throws in JVM tests): `SwitchAnswerTest` reads core answers.
    testImplementation("org.json:json:20240303")
    // The host JNA jar (not the AAR) so the JVM tests can load libjnidispatch and the core library.
    testImplementation("net.java.dev.jna:jna:5.19.1")
    // Compose UI checks that render a screen from the exact core state and assert the visible text (`UnreadableAccountsListTest`).
    testImplementation("org.robolectric:robolectric:4.14.1")
    // A server with one settings document per account (`ProfileSwitchSyncTest`), the version `:rustcore` uses.
    testImplementation("com.squareup.okhttp3:mockwebserver:4.12.0")
    testImplementation("androidx.compose.ui:ui-test-junit4")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
    // Only for the device tests (`CertificatesTest`), on the emulator.
    androidTestImplementation("androidx.test:runner:1.6.2")
    androidTestImplementation("androidx.test.ext:junit:1.2.1")
    // The real-window tap test (`EdgeToEdgeTapTest`).
    androidTestImplementation(platform(libs.androidx.compose.bom))
    androidTestImplementation("androidx.compose.ui:ui-test-junit4")
}

// **Connecting devices is a switch, off** (`-Pshare=true`, with a core built by `SHARE=1 Werkzeuge/android-build-linux.sh`): without
// it only the empty names of `src/noshare` are compiled.
val share = findProperty("share") == "true"
android.sourceSets.getByName("main").kotlin.srcDir(if (share) "src/share/kotlin" else "src/noshare/kotlin")
if (share) {
    // Its texts, next to those of `main` and `direct` (`Texts.kt` reads every `<lang>.*.json`).
    android.sourceSets.getByName("main").assets.srcDir("src/share/assets")
    // What counts as this device's purchase besides the store's: the stored key in the direct build, nothing in the Play build.
    android.sourceSets.getByName("direct").kotlin.srcDir("src/shareDirect/kotlin")
    android.sourceSets.getByName("direct").assets.srcDir("src/shareDirect/assets")
    android.sourceSets.getByName("play").kotlin.srcDir("src/sharePlay/kotlin")
    // The link in the QR code opens the app (`ShareLinkActivity`).
    androidComponents.onVariants { it.sources.manifests.addStaticManifestFile("src/share/AndroidManifest.xml") }
}

// **The subtitle typeface lives once in the repo** (`Sources/Shared/Assets/Inter-SemiBold.ttf`, the file the Apple overlay
// draws with) and is shipped as an asset under `fonts/`; `TextCaptionView` reads it from there, so the letters are the same.
val copySubtitleFont by tasks.registering(Copy::class) {
    from(rootProject.file("../Sources/Shared/Assets/Inter-SemiBold.ttf"))
    into(layout.buildDirectory.dir("generated/subtitlefont/fonts"))
}
android.sourceSets.getByName("main").assets.srcDir(file("build/generated/subtitlefont"))
tasks.named("preBuild") { dependsOn(copySubtitleFont) }

// **The licence texts live once in the repo** (`LICENSES/`) and are shipped as assets under
// `licenses/` at build time; the "Open-source licences" page reads them from there.
val copyLicenses by tasks.registering(Copy::class) {
    from(rootProject.file("../LICENSES"))
    into(layout.buildDirectory.dir("generated/licenses/licenses"))
}
android.sourceSets.getByName("main").assets.srcDir(file("build/generated/licenses"))
tasks.named("preBuild") { dependsOn(copyLicenses) }

// **"What's new" lives once in the package** (`whatsnew/<version>.json`) and is shipped as an asset
// under `whatsnew/`; the sheet reads the entry for this version from there.
val copyWhatsNew by tasks.registering(Copy::class) {
    from(rootProject.file("../Packages/JellyfinKit/Sources/JellyfinKit/Resources/whatsnew"))
    into(layout.buildDirectory.dir("generated/whatsnew/whatsnew"))
}
android.sourceSets.getByName("main").assets.srcDir(file("build/generated/whatsnew"))
tasks.named("preBuild") { dependsOn(copyWhatsNew) }
