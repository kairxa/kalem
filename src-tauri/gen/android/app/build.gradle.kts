import groovy.json.JsonSlurper
import java.util.Properties
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("rust")
}

val tauriProperties = Properties().apply {
    val propFile = file("tauri.properties")
    if (propFile.exists()) {
        propFile.inputStream().use { load(it) }
    }
}

// Keep direct Gradle and Tauri builds on the same release number.
val repo = rootDir.resolve("../../..").canonicalFile
val versionConfig = repo.resolve("src-tauri/tauri.conf.json")
val releaseVersion = (JsonSlurper().parseText(providers.fileContents(layout.file(provider { versionConfig }).get()).asText.get())
    as Map<*, *>)["version"] as String
val releaseCode = providers.exec {
    workingDir(repo)
    commandLine("bun", "scripts/android-version.ts")
}.standardOutput.asText.get().trim().toInt()
for ((property, expected) in mapOf("versionName" to releaseVersion, "versionCode" to releaseCode.toString())) {
    val generated = tauriProperties.getProperty("tauri.android.$property")
    require(generated == null || generated == expected) {
        "Tauri's generated $property is $generated, expected $expected; use scripts/build-android.sh, or bun scripts/bump-version.ts <version> after a bump"
    }
}

val kalemStaging = providers.gradleProperty("kalemStaging").isPresent

android {
    compileSdk = 36
    namespace = "ink.kalem"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = "ink.kalem"
        minSdk = 30
        targetSdk = 36
        versionCode = releaseCode
        versionName = releaseVersion
    }
    buildTypes {
        getByName("debug") {
            applicationIdSuffix = ".debug"
            manifestPlaceholders["usesCleartextTraffic"] = "true"
            isDebuggable = true
            isJniDebuggable = true
            isMinifyEnabled = false
            packaging {
                jniLibs.keepDebugSymbols.add("*/arm64-v8a/*.so")
                jniLibs.keepDebugSymbols.add("*/x86_64/*.so")
            }
        }
        getByName("release") {
            if (kalemStaging) {
                applicationIdSuffix = ".staging"
            }
            optimization {
               enable = true
            }
            proguardFiles(
                *fileTree(".") {
                  include("**/*.pro")
                  exclude("build/**")
                }.files.toTypedArray()
            )
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = JavaVersion.VERSION_1_8
    }
    buildFeatures {
        buildConfig = true
    }
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_1_8
    }
}

rust {
    rootDirRel = "../../../"
}

dependencies {
    implementation("androidx.webkit:webkit:1.14.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.activity:activity-ktx:1.10.1")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.1.4")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.5.0")
}

apply(from = file("tauri.build.gradle.kts"))
