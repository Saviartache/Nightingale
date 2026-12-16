plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

val native = rootProject.file("native")
val repo = rootDir.parentFile
val ndkRevision = "30.0.16248370"
val minimumApi = 26
val abi = providers.gradleProperty("nightingaleAbi").orElse("arm64-v8a").get()
require(abi == "arm64-v8a" || abi == "x86_64")
val appVersion = repo.resolve("Cargo.toml").useLines { lines ->
    lines.first { it.startsWith("version = ") }.substringAfter('"').substringBefore('"')
}

android {
    namespace = "io.github.saviartache.nightingale"
    compileSdk = 37
    compileSdkMinor = 2
    ndkVersion = ndkRevision
    defaultConfig {
        applicationId = "io.github.saviartache.nightingale"
        minSdk = minimumApi
        targetSdk = 37
        versionCode = 1
        versionName = appVersion
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_21
        targetCompatibility = JavaVersion.VERSION_21
    }
    buildFeatures { compose = true }
    sourceSets["main"].assets.directories += repo.resolve("vendor/rust-ui-kit/assets/fonts").absolutePath
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }
}

abstract class BuildRust : Exec() {
    @get:OutputDirectory abstract val destination: DirectoryProperty
}

val sdk = androidComponents.sdkComponents.sdkDirectory
val libraries = layout.buildDirectory.dir("generated/jniLibs/$abi")
val rustLibrary = tasks.register<BuildRust>("buildRust") {
    destination.set(libraries)
    workingDir(native)
    val ndk = sdk.get().dir("ndk/$ndkRevision")
    environment("ANDROID_NDK_HOME", ndk.asFile)
    environment("ANDROID_NDK_ROOT", ndk.asFile)
    environment("ANDROID_NDK", ndk.asFile)
    commandLine("cargo", "ndk", "-t", abi, "--platform", minimumApi.toString(), "-o", libraries.get().asFile,
        "build", "--release", "--locked")
    inputs.files(native.resolve("Cargo.toml"), native.resolve("Cargo.lock"), repo.resolve("Cargo.toml"),
        repo.resolve("rust-toolchain.toml"), repo.resolve("build.rs"))
    inputs.dir(native.resolve("src"))
    inputs.dir(repo.resolve("src"))
    inputs.dir(repo.resolve("scripts/migrations"))
    inputs.property("ndkVersion", ndkRevision)
    inputs.property("minimumApi", minimumApi)
    inputs.property("abi", abi)
}

androidComponents.onVariants { variant ->
    variant.sources.jniLibs?.addGeneratedSourceDirectory(rustLibrary, BuildRust::destination)
}

val verifierVersion = native.resolve("Cargo.lock").readLines().let { lines ->
    val index = lines.indexOf("name = \"rustls-platform-verifier-android\"")
    check(index >= 0)
    lines[index + 1].substringAfter('"').substringBefore('"')
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.0")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.11.1")
    implementation("androidx.media3:media3-session:1.11.1")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0")
    implementation("org.rustls:rustls-platform-verifier:$verifierVersion")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
}
