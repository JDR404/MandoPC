plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "dev.mandopc"
    compileSdk = 35

    defaultConfig {
        applicationId = "dev.mandopc"
        minSdk = 26
        targetSdk = 35
        versionCode = 6
        versionName = "2.3.1"
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            // Firma de pruebas; scripts/compilar-android.ps1 firma despues con la clave propia.
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }
    buildFeatures { compose = true }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2024.12.01")
    implementation(composeBom)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.8.7")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.8.7")
    implementation("com.squareup.okhttp3:okhttp:4.12.0")

    testImplementation("junit:junit:4.13.2")
    // En las pruebas de PC no existe el org.json de Android.
    testImplementation("org.json:json:20240303")
}

// La prueba contra el servidor Rust solo corre si se le indica el codigo de vinculacion.
tasks.withType<Test>().configureEach {
    systemProperty("mandopc.code", System.getenv("MANDOPC_CODE") ?: "")
    outputs.upToDateWhen { false }
}
