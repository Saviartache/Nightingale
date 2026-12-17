import org.jetbrains.kotlin.gradle.dsl.JvmTarget
import org.jetbrains.kotlin.gradle.plugin.KotlinPlatformType

plugins {
    kotlin("multiplatform") version "2.4.21"
    id("org.jetbrains.kotlin.plugin.compose") version "2.4.21"
    id("org.jetbrains.compose") version "1.13.0"
}

val appSources = file("../app/src/main/java/io/github/saviartache/nightingale")
val kit = file("../../vendor/rust-ui-kit/assets/fonts")
val previewAssets = tasks.register<Sync>("previewAssets") {
    from("../../assets/icon.svg") { into("drawable") }
    from(kit.resolve("ZedMonoNerdFontMono-Regular.ttf")) {
        into("font")
        rename { "zed_mono.ttf" }
    }
    from(kit.resolve("LICENSE.md")) { into("files") }
    into(layout.buildDirectory.dir("previewAssets"))
}

composeCompiler {
    targetKotlinPlatforms.set(setOf(KotlinPlatformType.wasm))
}

compose.resources {
    generateResClass = always
    packageOfResClass = "nightingale.preview.resources"
    customDirectory("wasmJsMain", layout.dir(previewAssets.map { it.destinationDir }))
}

kotlin {
    // Test the demo state on the host without initializing a browser or Skia.
    jvm { compilerOptions.jvmTarget.set(JvmTarget.JVM_21) }
    @OptIn(org.jetbrains.kotlin.gradle.ExperimentalWasmDsl::class)
    wasmJs {
        browser {
            commonWebpackConfig { outputFileName = "preview.js" }
        }
        binaries.executable()
    }
    sourceSets.commonMain {
        kotlin.srcDir(appSources)
        val shared = setOf("Models.kt", "Language.kt")
        kotlin.exclude { it.file.isFile && it.file.startsWith(appSources) && it.name !in shared }
        dependencies {
            implementation("org.jetbrains.compose.components:components-resources:1.13.0")
        }
    }
    sourceSets.wasmJsMain {
        resources.srcDir("../../assets")
        resources.exclude("tray.svg", "screenshots/**", "obs/**")
        // Keep the screen sources in one place. Android services and JNI stay out of the browser.
        kotlin.srcDir(appSources.resolve("ui"))
        kotlin.exclude("AndroidPlatform.kt", "Artwork.kt")
        dependencies {
            implementation("org.jetbrains.compose.ui:ui:1.13.0")
            implementation("org.jetbrains.compose.foundation:foundation:1.13.0")
            implementation("org.jetbrains.compose.material3:material3:1.13.0")
            implementation("org.jetbrains.androidx.lifecycle:lifecycle-runtime-compose:2.11.0")
            implementation("org.jetbrains.androidx.lifecycle:lifecycle-viewmodel:2.11.0")
            implementation("org.jetbrains.kotlinx:kotlinx-coroutines-core:1.11.0")
        }
    }
    sourceSets.commonTest.dependencies { implementation(kotlin("test")) }
}
