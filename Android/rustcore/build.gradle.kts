// The Rust core for Android (UniFFI Kotlin bindings + cdylib per ABI) and the Kotlin implementations of the
// traits the core asks the platform for. Replaces `:core` (Swift via swift-java) once nothing uses it.
// `Werkzeuge/rust-kern-android.sh` builds the .so files and generates the bindings into build/android-core.
plugins {
    alias(libs.plugins.android.library)
}

val rustOut = rootProject.layout.projectDirectory.dir("../build/android-core")

android {
    namespace = "de.paulherter.swiftly.rustcore"
    compileSdk { version = release(37) { minorApiLevel = 1 } }
    defaultConfig { minSdk = 28; consumerProguardFiles("consumer-rules.pro") }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    // Same flavors as :phone, so each phone flavor takes its own core: Play without the direct-only supporter-key symbols.
    flavorDimensions += "distribution"
    productFlavors {
        create("play") { dimension = "distribution" }
        create("direct") { dimension = "distribution" }
    }
    sourceSets {
        // One pure-Kotlin file (CoreWords) that the Rust shell's Gradle project compiles too.
        // AGP 9 built-in Kotlin compiles only the `kotlin` source dirs: generated Kotlin goes there, not into `java`.
        getByName("main") { kotlin.srcDir("src/words/kotlin") }
        for (flavor in listOf("play", "direct")) {
            getByName(flavor) {
                kotlin.srcDir(rustOut.dir("$flavor/kotlin"))
                jniLibs.srcDir(rustOut.dir("$flavor/jniLibs"))
            }
        }
    }
    testOptions {
        // `android.util.Log` calls in the host code (the HTTP client logs a failed exchange) must not throw in JVM tests.
        unitTests.isReturnDefaultValues = true
        unitTests.all {
            val flavor = if (it.name.contains("Play")) "play" else "direct"
            it.systemProperty("jna.library.path", rustOut.dir("$flavor/host").asFile.absolutePath)
            // No expectation depends on the machine: the test JVM is English (US) and UTC, a test that wants another language asks the core.
            it.systemProperty("user.language", "en"); it.systemProperty("user.country", "US"); it.systemProperty("user.timezone", "UTC")
        }
    }
}

dependencies {
    // JNA 5.17.0 is the first release whose libjnidispatch.so is aligned to 16 KB pages (jna#1647/#1654). Never below 5.18.1:
    // 5.17.0 sorts its cached field list in place without a lock (jna#1686), which killed the app at launch; 5.19.0 has an old-Android
    // regression (jna#1730). Werkzeuge/jna-version-guard.py enforces this.
    api("net.java.dev.jna:jna:5.19.1@aar")
    implementation("androidx.annotation:annotation:1.9.1")
    implementation(libs.kotlinx.coroutines.android)
    implementation("com.squareup.okhttp3:okhttp:4.12.0")
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20240303")
    testImplementation("com.squareup.okhttp3:mockwebserver:4.12.0")
    testImplementation("net.java.dev.jna:jna:5.19.1")
    testImplementation("org.jetbrains.kotlinx:kotlinx-coroutines-test:1.10.2")
}
