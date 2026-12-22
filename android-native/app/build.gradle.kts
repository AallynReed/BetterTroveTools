plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

providers.gradleProperty("bttBuildDir").orNull?.let { layout.buildDirectory = file(it) }

val jniLibs = file(
    providers.gradleProperty("bttJniLibs").orNull
        ?: throw GradleException("bttJniLibs is not set. Build with android-native/build.ps1, which compiles btt-core first."),
)

abstract class CoreAssets : DefaultTask() {
    @get:Internal
    abstract val repo: DirectoryProperty

    @get:Input
    abstract val folders: ListProperty<String>

    @get:InputFiles
    @get:PathSensitive(PathSensitivity.RELATIVE)
    val sources: Provider<List<Directory>> get() = folders.map { all -> all.map { repo.get().dir(it) } }

    @get:OutputDirectory
    abstract val output: DirectoryProperty

    @get:Inject
    abstract val files: FileSystemOperations

    @TaskAction
    fun run() {
        files.sync {
            folders.get().forEach { folder -> from(repo.dir(folder)) { into("core/$folder") } }
            into(output)
        }
    }
}

val coreAssets = tasks.register<CoreAssets>("coreAssets") {
    repo = rootProject.file("..")
    folders = listOf("web/assets/data", "web/assets/locale", "native/locale")
}

android {
    namespace = "net.aallyn.btt"
    compileSdk = 37
    ndkVersion = "29.0.14206865"

    defaultConfig {
        applicationId = "net.aallyn.btt.proof"
        minSdk = 26
        targetSdk = 37
        versionCode = 1
        versionName = "proof"
    }

    buildFeatures.compose = true
    sourceSets["main"].jniLibs.directories.add(jniLibs.path)
}

androidComponents.onVariants { variant ->
    variant.sources.assets!!.addGeneratedSourceDirectory(coreAssets, CoreAssets::output)
}

val requireCore = tasks.register("requireCore") {
    val libs = listOf("arm64-v8a", "x86_64").map { jniLibs.resolve("$it/libbtt_android.so") }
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
