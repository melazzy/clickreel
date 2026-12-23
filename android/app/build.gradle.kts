plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "app.clickreel"
    compileSdk = 36
    defaultConfig {
        applicationId = "app.clickreel"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "1.0.0"
    }
    val keystore: String? = System.getenv("CLICKREEL_KEYSTORE")
    signingConfigs {
        if (keystore != null) create("own") {
            storeFile = file(keystore)
            storePassword = System.getenv("CLICKREEL_KEYSTORE_PASSWORD")
            keyPassword = storePassword
            keyAlias = System.getenv("CLICKREEL_KEY_ALIAS")
        }
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            signingConfig = signingConfigs.getByName(if (keystore != null) "own" else "debug")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    testOptions.unitTests.isIncludeAndroidResources = true
    lint {
        // The app is given out as a file, not through a store.
        disable += setOf("ExpiredTargetSdkVersion", "OldTargetApi", "GradleDependency", "AndroidGradlePluginVersion")
        // The window coordinates here are screen pixels, which have no reading direction.
        disable += setOf("RtlHardcoded")
        disable += setOf("SetTextI18n", "HardcodedText")
    }
}

kotlin { compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) } }

dependencies {
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.robolectric:robolectric:4.16")
}
