// The Compose twin of the SwiftlyDesign package (Packages/SwiftlyDesign): tokens, motion and every shared part, one file per
// SwiftUI part with the same name and modes. Phone and TV both build their pages from these parts only.
plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.roborazzi)
}

android {
    namespace = "de.paulherter.swiftly.design"
    compileSdk { version = release(37) { minorApiLevel = 1 } }
    defaultConfig { minSdk = 28 }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures { compose = true }
    testOptions {
        // Robolectric needs the merged resources (fonts) to render the parts.
        unitTests.isIncludeAndroidResources = true
        unitTests.all { it.systemProperty("user.language", "en"); it.systemProperty("user.country", "US") }
    }
}

// PNGs of the parts on the JVM: `./gradlew :design:recordRoborazziDebug` writes build/outputs/roborazzi.
roborazzi { outputDir.set(file("build/outputs/roborazzi")) }

dependencies {
    api(platform(libs.androidx.compose.bom))
    api(libs.androidx.ui)
    api(libs.androidx.foundation)
    implementation(libs.androidx.material3)
    api(libs.haze)
    api(libs.haze.blur)
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.robolectric:robolectric:${libs.versions.robolectric.get()}")
    testImplementation("androidx.compose.ui:ui-test-junit4")
    testImplementation(libs.roborazzi)
    testImplementation(libs.roborazzi.compose)
    testImplementation(libs.roborazzi.junit.rule)
    debugImplementation("androidx.compose.ui:ui-test-manifest")
}

// Root-cause guard: the Kotlin tokens and look tables must equal what gen_look makes from design/tokens/tokens-final.json,
// and the difference registry (design/register) must match the "Differs from iOS" comments.
val checkTokens = tasks.register<Exec>("checkTokens") {
    workingDir = rootProject.projectDir.parentFile
    commandLine("cargo", "run", "-q", "--locked", "-p", "swiftly-design", "--bin", "gen_look", "--", "--check")
}
tasks.matching { it.name == "check" }.configureEach { dependsOn(checkTokens) }
