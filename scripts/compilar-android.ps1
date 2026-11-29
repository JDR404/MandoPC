# Compila la app Android (Kotlin) y crea dist\MandoPC.apk.
# Uso:  .\compilar-android.ps1            solo compila y ejecuta las pruebas
#       .\compilar-android.ps1 -Instalar IP:PUERTO
param([string]$Instalar)

$ErrorActionPreference = 'Stop'
$raiz = Split-Path $PSScriptRoot
$sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { 'C:\Android\Sdk' }
$jdk = 'C:\Program Files\Eclipse Adoptium\jdk-17.0.13.11-hotspot'
if (Test-Path $jdk) { $env:JAVA_HOME = $jdk }
$env:ANDROID_HOME = $sdk

Push-Location "$raiz\android"
try {
    .\gradlew.bat testReleaseUnitTest assembleRelease --console=plain
    if ($LASTEXITCODE -ne 0) { throw 'Fallo la compilacion' }
    New-Item -ItemType Directory -Force "$raiz\dist" | Out-Null
    Copy-Item app\build\outputs\apk\release\app-release.apk "$raiz\dist\MandoPC.apk" -Force
    $mb = [math]::Round((Get-Item "$raiz\dist\MandoPC.apk").Length / 1MB, 1)
    Write-Host "Listo: dist\MandoPC.apk ($mb MB)"

    if ($Instalar) {
        & "$sdk\platform-tools\adb.exe" -s $Instalar install -r "$raiz\dist\MandoPC.apk"
        if ($LASTEXITCODE -ne 0) { throw 'Fallo la instalacion' }
    }
}
finally {
    Pop-Location
}
