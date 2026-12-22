plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

providers.gradleProperty("bttBuildDir").orNull?.let { layout.buildDirectory = file(it) }

val jniLibs = file(
    providers.gradleProperty("bttJniLibs").orNull
        ?: throw GradleException("bttJniLibs is not set. Build with android-native/build.ps1, which compiles btt-core first."),
)

val abis = listOf("arm64-v8a", "armeabi-v7a", "x86_64")

abstract class CoreAssets : DefaultTask() {
    @get:Internal
    abstract val repo: DirectoryProperty

    /** Where each file or folder of the repo goes in the assets. Core reads files, so `core/` is unpacked. */
    @get:Input
    abstract val folders: MapProperty<String, String>

    @get:InputFiles
    @get:PathSensitive(PathSensitivity.RELATIVE)
    val sources: Provider<List<RegularFile>> get() = folders.map { all -> all.keys.map { repo.get().file(it) } }

    @get:OutputDirectory
    abstract val output: DirectoryProperty

    @get:Inject
    abstract val files: FileSystemOperations

    @TaskAction
    fun run() {
        files.sync {
            folders.get().forEach { (folder, target) -> from(repo.file(folder)) { into(target) } }
            into(output)
        }
    }
}

val coreAssets = tasks.register<CoreAssets>("coreAssets") {
    repo = rootProject.file("..")
    folders = mapOf("web/assets/data" to "core/web/assets/data", "web/assets/locale" to "locale", "native/locale" to "locale-native", "LICENSE" to "core", "NOTICE" to "core", "native/assets/fonts/product_sans.ttf" to "fonts", "web/assets/favicon.png" to "images", "web/assets/gems" to "images/gems", "web/assets/images/classes" to "images/classes", "web/assets/images/biomes" to "images/biomes", "web/assets/images/no_preview.png" to "images")
}

val appVersion = (groovy.json.JsonSlurper().parse(rootProject.file("../metadata.json")) as Map<*, *>)["APP_VERSION"] as String

android {
    namespace = "net.aallyn.btt"
    compileSdk = 37
    ndkVersion = "29.0.14206865"

    defaultConfig {
        applicationId = providers.gradleProperty("bttApplicationId").getOrElse("net.aallyn.btt")
        minSdk = 26
        targetSdk = 37
        versionName = appVersion
        versionCode = appVersion.filter(Char::isDigit).toInt()
        ndk.abiFilters += abis
    }

    System.getenv("ANDROID_KEYSTORE_PATH")?.let { keystore ->
        fun env(name: String) = System.getenv(name) ?: throw GradleException("$name is not set.")
        signingConfigs.create("release") {
            storeFile = file(keystore)
            storePassword = env("ANDROID_KEYSTORE_PASSWORD")
            keyAlias = env("ANDROID_KEY_ALIAS")
            keyPassword = env("ANDROID_KEY_PASSWORD")
        }
    }

    buildTypes.named("debug") { applicationIdSuffix = ".proof" }
    buildTypes.named("release") {
        signingConfig = signingConfigs.findByName("release")
        isMinifyEnabled = true
        isShrinkResources = true
        proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
    }

    buildFeatures.compose = true
    sourceSets["main"].jniLibs.directories.add(jniLibs.path)
}

androidComponents.onVariants { variant ->
    variant.sources.assets!!.addGeneratedSourceDirectory(coreAssets, CoreAssets::output)
}

val requireCore = tasks.register("requireCore") {
    val libs = abis.map { jniLibs.resolve("$it/libbtt_android.so") }
    doLast {
        libs.forEach { if (!it.isFile) throw GradleException("$it is missing. Run android-native/build.ps1.") }
    }
}
tasks.named("preBuild") { dependsOn(requireCore) }

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.09.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.0")
}
