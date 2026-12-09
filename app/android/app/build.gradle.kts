plugins {
    id("com.android.application")
    kotlin("android")
}

/**
 * `major * 10000 + minor * 100 + patch`, so every release's versionCode
 * is higher than the last one's without a second number to keep in step.
 */
fun versionCodeOf(versionName: String): Int {
    val parts = versionName.split(".").map { it.toIntOrNull() }
    require(parts.size == 3 && parts.all { it != null }) {
        "versionName `$versionName` is not MAJOR.MINOR.PATCH"
    }
    val (major, minor, patch) = parts.map { it!! }
    require(minor < 100 && patch < 100) {
        "versionName `$versionName`: minor and patch must stay below 100 to fit the versionCode"
    }
    return major * 10000 + minor * 100 + patch
}

/** The key that signs published APKs, when the environment provides it (CI does). */
val releaseKeystore: String? = System.getenv("IMMERMEMO_RELEASE_KEYSTORE")

android {
    namespace = "dev.immermemo.app"
    compileSdk = 34

    defaultConfig {
        applicationId = "dev.immermemo.app"
        minSdk = 26
        targetSdk = 34
        // `sisho release` rewrites this (see .config/sisho/release.ctmt).
        versionName = "0.1.0"
        versionCode = versionCodeOf(versionName!!)
    }

    // The jniLibs directory is populated by `cargo ndk` before this build
    // runs (see ../../../justfile's `apk` recipe), not by a Gradle task --
    // keeps the Rust cross-compile step independently runnable/debuggable.
    sourceSets {
        getByName("main") {
            jniLibs.srcDirs("src/main/jniLibs")
        }
    }

    packaging {
        jniLibs {
            // The whole point of this migration: cargo-apk writes
            // android:extractNativeLibs="false" to the manifest but still
            // Deflates the .so (see app/Cargo.toml's old TODO), which
            // Android 11+ rejects. AGP has stored libs uncompressed and
            // page-aligned here by default since 3.6.0.
            useLegacyPackaging = false
        }
    }

    signingConfigs {
        getByName("debug") {
            // Same local debug keystore cargo-apk used (see nix/dev.nix's
            // shellHook) -- sideloading onto one's own phone, not for
            // distribution.
            storeFile =
                file(
                    System.getenv("CARGO_APK_RELEASE_KEYSTORE")
                        ?: "${System.getProperty("user.home")}/.android/debug.keystore",
                )
            storePassword = System.getenv("CARGO_APK_RELEASE_KEYSTORE_PASSWORD") ?: "android"
            keyAlias = "androiddebugkey"
            keyPassword = System.getenv("CARGO_APK_RELEASE_KEYSTORE_PASSWORD") ?: "android"
        }
        // The published APKs' key (.github/workflows/release.yml). A PKCS12
        // keystore has one password for the store and the key.
        if (releaseKeystore != null) {
            create("release") {
                storeFile = file(releaseKeystore)
                storePassword = System.getenv("IMMERMEMO_RELEASE_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("IMMERMEMO_RELEASE_KEY_ALIAS")
                keyPassword = System.getenv("IMMERMEMO_RELEASE_KEYSTORE_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            // Without the release key (a local `just apk`), release builds
            // keep the debug key, for sideloading onto one's own phone.
            signingConfig =
                signingConfigs.getByName(if (releaseKeystore != null) "release" else "debug")
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions {
        jvmTarget = "17"
    }
}

dependencies {
    // Holds the system splash screen open past NativeActivity's own
    // startup (see MainActivity.kt) until Slint's first frame has
    // rendered. Pinned to 1.0.1, not the newer 1.2.0: 1.2.0's AAR
    // metadata requires compileSdk 35+, and the next stable line after
    // 1.0.1 (1.1.0) never shipped past -rc01 -- compileSdk here stays
    // at 34 since this nix dev shell only provides the android-34 SDK
    // platform.
    implementation("androidx.core:core-splashscreen:1.0.1")
}
