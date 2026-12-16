pluginManagement {
    repositories {
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositories {
        mavenCentral()
        google { content { includeGroupByRegex("androidx\\..*") } }
    }
}

rootProject.name = "nightingale-preview"
