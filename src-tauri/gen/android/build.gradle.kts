buildscript {
    configurations.classpath { resolutionStrategy.activateDependencyLocking() }
    repositories {
        google()
        mavenCentral()
    }
    dependencies {
        classpath("com.android.tools.build:gradle:9.3.1")
        classpath("org.jetbrains.kotlin:kotlin-gradle-plugin:2.2.10")
    }
}

val projectOutputs = file("build").canonicalFile
val gateOutputs = providers.gradleProperty("kalemGate").isPresent
val stagingOutputs = providers.gradleProperty("kalemStaging").isPresent
val buildOutputs = when {
    gateOutputs -> projectOutputs.resolve("gate")
    stagingOutputs -> projectOutputs.resolve("staging")
    else -> projectOutputs
}
allprojects {
    dependencyLocking {
        lockAllConfigurations()
        if (projectDir != rootDir) {
            lockFile.set(rootDir.resolve("gradle/locks/${name}.lockfile"))
        }
    }
    if (gateOutputs || stagingOutputs || (project != rootProject && path != ":app")) {
        // External Tauri modules live in the Cargo registry. Keep their outputs on the Android disk.
        val module = path.removePrefix(":").replace(':', '/').ifEmpty { "root" }
        layout.buildDirectory.set(buildOutputs.resolve(module))
    }
    repositories {
        google()
        mavenCentral()
    }
}

tasks.register("clean").configure {
    delete("build")
}

