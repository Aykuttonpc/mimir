import java.io.File
import java.util.Properties

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.compose.compiler)
    alias(libs.plugins.google.services)   // ADR-017: FCM
}

// Release imzalama parametreleri repo disinda: signing.properties (gitignored).
// Dosya yoksa build kirilmaz, debug key'e duser — ama o key public repo'da oldugu
// icin o cikti dagitilamaz.
val signingProps = Properties().apply {
    val propsFile = rootProject.file("signing.properties")
    if (propsFile.exists()) propsFile.inputStream().use { load(it) }
}
// Yol başka bir makineye aitse (ör. Linux'ta Windows yolu) dosya bulunamaz;
// derleme kırılmak yerine debug key'e düşer.
val releaseStoreFile: File? = signingProps.getProperty("storeFile")?.let { path ->
    File(path).takeIf { it.isAbsolute } ?: File(rootProject.projectDir, path)
}
val hasReleaseSigning = releaseStoreFile?.isFile == true

if (!hasReleaseSigning) {
    logger.warn(
        "Release keystore bulunamadi -> release build DEBUG key ile imzalanacak. " +
        "O keystore ve parolasi public repo'da; bu ciktiyi DAGITMA."
    )
}

android {
    namespace = "com.aykutcincik.mimir"
    compileSdk = 34

    defaultConfig {
        applicationId = "com.aykutcincik.mimir"
        minSdk = 24
        targetSdk = 34
        versionCode = 26
        versionName = "1.5.0"

        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"

        // Şifreleme çekirdeği yalnızca bu mimariler için derlenir.
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a", "x86_64") }
    }

    // Sabit debug keystore — her build ayni imzayi uretir, APK seamless update
    // (Android signature mismatch ile "uygulama yuklenemedi" hatasi olmaz).
    // Parolasi bilerek repo'da: bu key SADECE debug icin, guvenlik sinirinda degil.
    signingConfigs {
        create("mimirDebug") {
            storeFile = file("mimir-debug.keystore")
            storePassword = "mimirdebug"
            keyAlias = "mimirdebug"
            keyPassword = "mimirdebug"
        }

        if (hasReleaseSigning) {
            create("release") {
                storeFile = releaseStoreFile
                storePassword = signingProps.getProperty("storePassword")
                keyAlias = signingProps.getProperty("keyAlias")
                keyPassword = signingProps.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        debug {
            signingConfig = signingConfigs.getByName("mimirDebug")
        }
        release {
            isMinifyEnabled = false
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.getByName(
                if (hasReleaseSigning) "release" else "mimirDebug"
            )
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true   // T-039: BuildConfig.VERSION_NAME erişimi için
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    // src/uniffi: crypto/build-android.sh'in ürettiği Kotlin bağları (depoya girmez).
    sourceSets["main"].java.srcDirs("src/main/kotlin", "src/uniffi/kotlin")

    sourceSets["main"].assets.srcDir(layout.buildDirectory.dir("room-assets"))

    // Kural sınamaları Android sınıfı çağırmaz; yalnızca yüklenmeleri hata vermesin.
    testOptions { unitTests.isReturnDefaultValues = true }

    packaging {
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
        }
    }
}

// Oda ekranı PC ile aynı dosyalardır; kopyası depoya girmez.
val copyRoomPages = tasks.register<Sync>("copyRoomPages") {
    from(rootProject.file("../desktop/app/ui")) {
        include("room.html", "style.css", "room.css", "dom.js", "room.js", "tur.js", "levels.js", "lessons.js", "phone.js", "odul/*.webp",
            "tur-sahne.js", "odul/tur-*.glb", "three/three.module.min.js", "three/three.core.min.js")
        into("room")
    }
    into(layout.buildDirectory.dir("room-assets"))
}
tasks.named("preBuild") { dependsOn(copyRoomPages) }

dependencies {
    implementation(project(":data"))

    // AndroidX core
    implementation(libs.androidx.core.ktx)

    // Compose
    val composeBom = platform(libs.compose.bom)
    implementation(composeBom)
    androidTestImplementation(composeBom)

    implementation(libs.compose.ui)
    implementation(libs.compose.ui.graphics)
    implementation(libs.compose.ui.tooling.preview)
    implementation(libs.compose.foundation)
    implementation(libs.compose.material3)
    implementation(libs.compose.material.icons.extended)
    debugImplementation(libs.compose.ui.tooling)

    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.ktx)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.navigation.compose)

    // DataStore — JWT secure storage
    implementation(libs.androidx.datastore.preferences)

    // Splash (Android 12+ API + backport for 6+)
    implementation(libs.androidx.core.splashscreen)

    // Coroutines (Android dispatcher)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.kotlinx.coroutines.rx3)

    // SignalR Java client (T-037 real-time DM) — Android-only şu an, Sprint #6 KMP refactor
    implementation(libs.microsoft.signalr)

    // FCM (ADR-017) — signal-only push, sadece messaging artifact (Auth/Firestore yok)
    implementation(platform(libs.firebase.bom))
    implementation(libs.firebase.messaging.ktx)

    // Birebir ve grup aramaları
    implementation(libs.webrtc.android)

    // Uçtan uca şifreleme çekirdeği (Rust) JNA üzerinden çağrılır
    implementation("${libs.jna.get()}@aar")

    // Arkadaş kodu QR
    implementation(libs.zxing.core)
    implementation(libs.play.services.code.scanner)

    testImplementation(libs.junit)
    testImplementation(libs.json)
    testImplementation(libs.kotlinx.coroutines.test)
    androidTestImplementation(libs.junit)
    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.androidx.test.ext.junit)
    // Compose sınaması eski bir Espresso getirir; runner ile aynı kuşaktan olsun.
    androidTestImplementation(libs.androidx.test.espresso.core)
    androidTestImplementation(libs.compose.ui.test.junit4)
    androidTestImplementation(libs.kotlinx.coroutines.test)
}
