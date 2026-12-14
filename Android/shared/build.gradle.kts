// What phone and TV share: style, texts, later player and images.
plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
}

android {
    namespace = "de.paulherter.swiftly.shared"
    compileSdk = 36
    defaultConfig { minSdk = 28 }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }
    buildFeatures { compose = true }
}

dependencies {
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.ui)
    implementation(libs.androidx.foundation)
    implementation(libs.androidx.material3)
    testImplementation("junit:junit:4.13.2")
}

// Root-cause guard: the committed text tables must equal the generator output (Werkzeuge/texts-to-android.py).
val checkTexts = tasks.register<Exec>("checkTexts") {
    workingDir = rootProject.projectDir.parentFile
    commandLine("bash", "Werkzeuge/check-android-texts.sh")
}
tasks.matching { it.name == "check" }.configureEach { dependsOn(checkTexts) }
