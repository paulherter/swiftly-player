// FFmpeg audio decoder extension for Media3 (androidx/media "decoder_ffmpeg", Apache-2.0), plus the LGPL FFmpeg
// shared libraries. Java sources and .so files come from Werkzeuge/media3-ffmpeg-bauen.sh; the .so files are not
// committed (src/main/jniLibs is ignored). Without them the module still builds and `FfmpegLibrary.isAvailable()`
// is false, so the app just falls back to what the device decodes itself.
plugins {
    alias(libs.plugins.android.library)
}

android {
    namespace = "androidx.media3.decoder.ffmpeg"
    compileSdk { version = release(37) { minorApiLevel = 1 } }
    defaultConfig { minSdk = 28; consumerProguardFiles("consumer-rules.pro") }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    api(libs.androidx.media3.decoder)
    implementation(libs.androidx.media3.exoplayer)
    implementation(libs.androidx.media3.common)
    implementation("androidx.annotation:annotation:1.9.1")
    compileOnly("org.checkerframework:checker-qual:3.49.0")
}

// **A release build without the FFmpeg libraries fails here** instead of shipping a player that cannot decode E-AC-3,
// AC-3, DTS or TrueHD where the device's own decoder breaks (1.1.0 shipped without them: the .so files are not committed
// and nothing built them). Debug builds may go without; `Werkzeuge/media3-ffmpeg-bauen.sh` makes them.
val requiredFfmpegLibs = listOf("libffmpegJNI.so", "libavcodec.so", "libavutil.so", "libswresample.so")
val requiredFfmpegAbis = listOf("arm64-v8a", "armeabi-v7a")
val checkFfmpegLibs by tasks.registering {
    val root = layout.projectDirectory.dir("src/main/jniLibs")
    // Local copies: a task action that reads the script's own vals captures the script object, which the configuration cache cannot store.
    val libs = requiredFfmpegLibs; val abis = requiredFfmpegAbis
    doLast {
        val missing = abis.flatMap { abi -> libs.map { "$abi/$it" } }
            .filter { !root.file(it).asFile.isFile }
        if (missing.isNotEmpty()) throw GradleException(
            "FFmpeg audio libraries missing in ${root.asFile}: ${missing.joinToString()}. " +
                "Run Werkzeuge/media3-ffmpeg-bauen.sh (see Android/ffmpeg/build.gradle.kts); a release must not ship without them.")
    }
}
tasks.matching { it.name == "preReleaseBuild" }.configureEach { dependsOn(checkFfmpegLibs) }
