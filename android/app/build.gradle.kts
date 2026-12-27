import java.util.Properties

plugins { id("com.android.application") }

/**
 * The signature of published versions lives outside the repository: `app.jks` and `app.properties`
 * (key, password) in the `NEXUS_FIRMA` folder, usually `~/.nexus-firma`. Without it, this PC's
 * test signature is used, which is fine for your own phone.
 */
val signing = File(System.getenv("NEXUS_FIRMA") ?: "${System.getProperty("user.home")}/.nexus-firma")
val secrets = signing.resolve("app.properties").takeIf(File::exists)?.let { file ->
    Properties().apply { file.inputStream().use(::load) }
}

android {
    namespace = "deck.nexus"
    compileSdk = 36
    defaultConfig {
        applicationId = "deck.nexus"
        minSdk = 30
        targetSdk = 36
        versionCode = 16
        versionName = "0.13"
    }
    signingConfigs {
        if (secrets != null) create("nexus") {
            storeFile = signing.resolve("app.jks")
            storePassword = secrets.getProperty("password")
            keyAlias = secrets.getProperty("key") ?: secrets.getProperty("chiave")
            keyPassword = secrets.getProperty("password")
        }
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            signingConfig = signingConfigs.getByName(if (secrets != null) "nexus" else "debug")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

/** Puts the app inside Nexus, which offers it to the phones: then a Nexus version must be published. */
tasks.register("embed") {
    dependsOn("assembleRelease")
    val apk = layout.buildDirectory.file("outputs/apk/release/app-release.apk")
    val to = rootDir.resolve("../crates/nexus-server/assets")
    val version = android.defaultConfig.versionCode.toString()
    doLast {
        apk.get().asFile.copyTo(to.resolve("nexus.apk"), overwrite = true)
        to.resolve("app-version.txt").writeText(version)
    }
}

dependencies {
    testImplementation("junit:junit:4.13.2")
    // In tests Android's own is empty.
    testImplementation("org.json:json:20240303")
}
