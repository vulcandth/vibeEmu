plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.aboutlibraries.android)
}

val monorepoRoot = layout.projectDirectory.dir("../..")
val generatedAssetsDir = layout.buildDirectory.dir("generated/assets")
val licenseAssetsDir = generatedAssetsDir.map { it.dir("licenses") }
val authorNote = layout.buildDirectory.file("generated/about/author.txt")
val cargoTargetDir = layout.buildDirectory.dir("cargo")
val cargoAbis = listOf("arm64-v8a", "armeabi-v7a", "x86_64", "x86")
val cargoPath = System.getenv("PATH")
val cargoBin = System.getenv("USERPROFILE")?.let { "$it\\.cargo\\bin" }
val defaultSdkRoot = File(System.getProperty("user.home"), "AppData/Local/Android/Sdk").invariantSeparatorsPath
val sdkRoot = System.getenv("ANDROID_SDK_ROOT") ?: System.getenv("ANDROID_HOME") ?: defaultSdkRoot
val ndkHome = "$sdkRoot/ndk/29.0.14206865"

// Public releases have used the same application ID since the first preview.
// A different ID would strand existing libraries in a separate installation.
val playerVersion = providers.gradleProperty("vibeEmuPlayerVersion").orNull
val playerCode = providers.gradleProperty("vibeEmuPlayerCode").orNull
// The review client is a separate, explicitly requested debug APK. Never
// reuse its native library or package ID for a distribution build.
val hardcoreReview = providers.gradleProperty("vibeEmuHardcoreReview").orNull == "true"
val generatedJniLibsDir = layout.buildDirectory.dir(
    if (hardcoreReview) "generated/reviewJniLibs" else "generated/jniLibs"
)
if (hardcoreReview) {
    require(playerVersion == null && playerCode == null) { "Hardcore review requires a local debug build." }
    androidComponents.beforeVariants(androidComponents.selector().withBuildType("release")) {
        it.enable = false
    }
}
if (playerVersion != null || playerCode != null) {
    require(Regex("""\d+\.\d+\.\d+(-preview\.[1-9]\d*)?""").matches(playerVersion.orEmpty()))
    val previousCode = providers.gradleProperty("vibeEmuPreviousCode").get().toInt()
    require((playerCode?.toIntOrNull() ?: 0) in (previousCode + 1)..2_100_000_000)
    androidComponents.beforeVariants(androidComponents.selector().withBuildType("debug")) {
        it.enable = false
    }
}

android {
    namespace = "com.example.vibeemua"
    compileSdk = 36

    ndkVersion = "29.0.14206865"

    defaultConfig {
        applicationId = if (playerVersion == null) "com.example.vibeemua" else "io.github.vulcandth.vibeemu.preview"
        minSdk = 24
        targetSdk = 36
        versionCode = playerCode?.toInt() ?: 1
        versionName = playerVersion ?: "1.0"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    buildTypes {
        debug {
            if (hardcoreReview) applicationIdSuffix = ".review"
        }
        release {
            isMinifyEnabled = false
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_11
        targetCompatibility = JavaVersion.VERSION_11
    }
    buildFeatures {
        compose = true
        buildConfig = true
    }

    sourceSets["main"].jniLibs.srcDirs(generatedJniLibsDir)
    sourceSets["androidTest"].assets.srcDir(monorepoRoot.dir("crates/vibe-emu-achievements/tests/fixtures"))

    // Generate license assets into build/ to avoid dirtying the repo, but still package them.
    sourceSets["main"].assets.srcDirs("src/main/assets", generatedAssetsDir)
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_11)
    }
}

// Keep the full author’s note in sync with the README, including in offline builds.
tasks.register("prepareAuthorNote") {
    val readme = monorepoRoot.file("README.md")
    inputs.file(readme)
    outputs.file(authorNote)
    doLast {
        val text = readme.asFile.readText().substringAfter("<!-- about-page-excerpt:start -->", "")
            .substringBefore("<!-- about-page-excerpt:end -->", "")
        check(text.isNotBlank()) { "Missing author’s note in README.md" }
        authorNote.get().asFile.apply {
            parentFile.mkdirs()
            writeText(text.trim().lines().joinToString("\n") { it.removePrefix(">").trim() }
                .replace("*", "").replace("_not_", "not").replace(Regex("(?<=\\S)\\n(?=\\S)"), " "))
        }
    }
}

// Use the same original cartridge as the desktop gallery. The APK includes
// no commercial game, test bundle or user-supplied boot ROM.
tasks.register<Copy>("bundleCloudrise") {
    from(monorepoRoot.file("examples/cloudrise/Cloudrise.gb"))
    into(generatedAssetsDir.map { it.dir("demo") })
}

tasks.register<Sync>("syncLicensesToAssets") {
    dependsOn("prepareAuthorNote")
    duplicatesStrategy = DuplicatesStrategy.EXCLUDE

    from(monorepoRoot.file("LICENSE")) { rename { "LICENSE.txt" } }
    from(monorepoRoot.file("THIRD_PARTY_LICENSES.md"))
    from(authorNote)
    from(monorepoRoot.file("crates/vibe-emu-mobile/vendor/libmobile-0.2.2/COPYING.LESSER")) {
        rename { "LGPL-3.0-or-later.txt" }
    }
    from(monorepoRoot.file("crates/vibe-emu-mobile/vendor/libmobile-0.2.2/COPYING")) {
        rename { "GPL-3.0.txt" }
    }

    into(licenseAssetsDir)
}

dependencies {
    testImplementation(libs.junit)
    androidTestImplementation(platform(libs.androidx.compose.bom))
    androidTestImplementation(libs.androidx.compose.testing)
    androidTestImplementation(libs.androidx.test.runner)
    debugImplementation(libs.androidx.compose.manifest)

    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.lifecycle.runtime.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.foundation)
    implementation(libs.androidx.ui)
    implementation(libs.androidx.ui.graphics)
    implementation(libs.androidx.ui.tooling.preview)
    implementation(libs.androidx.material3)
    implementation(libs.aboutlibraries.compose.core)
    implementation(libs.aboutlibraries.compose.m3)
    implementation(libs.aboutlibraries.core)
    implementation(libs.androidx.compose.icons)
    implementation(libs.kotlinx.coroutines.android)
    debugImplementation(libs.androidx.ui.tooling)
}

tasks.register<Exec>("cargoBuildAndroid") {
    group = "build"
    description = "Build the monorepo Android JNI crate via cargo-ndk"
    workingDir = monorepoRoot.asFile

    val packagedVersion = requireNotNull(android.defaultConfig.versionName)
    inputs.property("playerVersion", packagedVersion)
    inputs.property("hardcoreReview", hardcoreReview)
    inputs.property("cargoAbis", cargoAbis)

    inputs.file(monorepoRoot.file("Cargo.toml"))
    inputs.file(monorepoRoot.file("Cargo.lock"))
    inputs.file(monorepoRoot.file("crates/vibe-emu-android/Cargo.toml"))
    inputs.file(monorepoRoot.file("crates/vibe-emu-achievements/Cargo.toml"))
    inputs.file(monorepoRoot.file("crates/vibe-emu-achievements/build.rs"))
    inputs.dir(monorepoRoot.dir("crates/vibe-emu-achievements/src"))
    inputs.dir(monorepoRoot.dir("crates/vibe-emu-achievements/vendor"))
    inputs.file(monorepoRoot.file("crates/vibe-emu-core/Cargo.toml"))
    inputs.file(monorepoRoot.file("crates/vibe-emu-frontend/Cargo.toml"))
    inputs.file(monorepoRoot.file("crates/vibe-emu-mobile/Cargo.toml"))
    inputs.file(monorepoRoot.file("crates/vibe-emu-mobile-sys/Cargo.toml"))
    inputs.file(monorepoRoot.file("crates/vibe-emu-mobile-sys/build.rs"))
    inputs.dir(monorepoRoot.dir("crates/vibe-emu-android/src"))
    inputs.dir(monorepoRoot.dir("crates/vibe-emu-core/src"))
    inputs.dir(monorepoRoot.dir("crates/vibe-emu-frontend/src"))
    inputs.dir(monorepoRoot.dir("crates/vibe-emu-frontend/firmware/prebuilt"))
    inputs.dir(monorepoRoot.dir("crates/vibe-emu-mobile/src"))
    inputs.dir(monorepoRoot.dir("crates/vibe-emu-mobile-sys/src"))
    inputs.dir(monorepoRoot.dir("crates/vibe-emu-mobile/vendor/libmobile-0.2.2"))
    outputs.dir(generatedJniLibsDir)

    environment("VIBEEMU_APP_VERSION", packagedVersion)
    environment("VIBEEMU_RA_REVIEW", if (hardcoreReview) "1" else "0")
    if (hardcoreReview) environment("CARGO_PROFILE_DEV_DEBUG", "0")
    environment("CARGO_TARGET_DIR", cargoTargetDir.get().asFile.absolutePath)
    environment("ANDROID_NDK_HOME", ndkHome)
    environment("NDK_HOME", ndkHome)
    if (cargoBin != null && cargoPath != null) {
        environment("PATH", "$cargoBin;$cargoPath")
    }
    commandLine(
        "cargo",
        "ndk",
        "-t",
        cargoAbis.joinToString(","),
        "-o",
        generatedJniLibsDir.get().asFile.absolutePath,
        "build",
        "-p",
        "vibe-emu-android",
        *(if (hardcoreReview) emptyArray<String>() else arrayOf("--release")),
        "--locked",
    )
}

tasks.named("preBuild") {
    dependsOn("cargoBuildAndroid")
    dependsOn("bundleCloudrise")
    dependsOn("syncLicensesToAssets")
}
