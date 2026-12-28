import java.io.File
import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

fun loadReleaseSigningProps(): Properties? {
    val envPath = System.getenv("LATERNA_KEYSTORE_PATH")
    if (!envPath.isNullOrBlank()) {
        return Properties().apply {
            setProperty("storeFile", envPath)
            setProperty("storePassword", System.getenv("LATERNA_KEYSTORE_PASSWORD") ?: "")
            setProperty("keyAlias", System.getenv("LATERNA_KEY_ALIAS") ?: "laterna-magica")
            setProperty("keyPassword", System.getenv("LATERNA_KEY_PASSWORD") ?: "")
        }
    }
    val candidates = listOf(
        rootProject.file("keystore.properties"),
        File(System.getProperty("user.home"), ".android/laterna-magica-release.properties")
    )
    val found = candidates.firstOrNull { it.isFile } ?: return null
    return Properties().apply { found.inputStream().use { load(it) } }
}

val releaseSigningProps = loadReleaseSigningProps()

android {
    namespace = "de.spektrafilm.studio"
    compileSdk = 35

    defaultConfig {
        applicationId = "de.spektrafilm.studio"
        minSdk = 29 // Android 10+ (clean MediaStore without legacy storage permissions)
        targetSdk = 35
        versionCode = 101
        versionName = "1.0.1"

        ndk {
            abiFilters += listOf("arm64-v8a")
        }
    }

    signingConfigs {
        if (releaseSigningProps != null) {
            create("release") {
                storeFile = File(releaseSigningProps.getProperty("storeFile"))
                storePassword = releaseSigningProps.getProperty("storePassword")
                keyAlias = releaseSigningProps.getProperty("keyAlias")
                keyPassword = releaseSigningProps.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
            val releaseConfig = signingConfigs.findByName("release")
            if (releaseConfig != null) {
                signingConfig = releaseConfig
            } else {
                val wantsRelease = gradle.startParameter.taskNames.any {
                    it.contains("Release", ignoreCase = true)
                }
                if (wantsRelease) {
                    throw GradleException(
                        "Android release signing is not configured! Set LATERNA_KEYSTORE_PATH/PASSWORD/ALIAS/KEY_PASSWORD or create ~/.android/laterna-magica-release.properties."
                    )
                }
            }
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    buildFeatures {
        compose = true
    }

    packaging {
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
        }
    }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2025.02.00")
    implementation(composeBom)
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.activity:activity-compose:1.10.0")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.7")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.8.7")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-graphics")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20240303")
    debugImplementation("androidx.compose.ui:ui-tooling")
}
