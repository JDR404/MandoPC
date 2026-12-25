# Compila la app Android (Kotlin) y crea dist\MandoPC.apk.
# Uso:  .\compilar-android.ps1            solo compila y ejecuta las pruebas
#       .\compilar-android.ps1 -Instalar IP:PUERTO
# Si existe la carpeta de claves (MANDOPC_CLAVES, o C:\dev\claves-mandopc) firma con la clave
# propia; si no, el APK queda con la firma de pruebas de este PC.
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
    $claves = if ($env:MANDOPC_CLAVES) { $env:MANDOPC_CLAVES } else { 'C:\dev\claves-mandopc' }
    if (Test-Path "$claves\mandopc.jks") {
        $firmador = Get-ChildItem "$sdk\build-tools\*\apksigner.bat" | Sort-Object { [version]$_.Directory.Name } | Select-Object -Last 1
        # La clave anterior sigue firmando para Android 12 o menos; "linaje" autoriza el cambio.
        & $firmador.FullName sign --lineage "$claves\linaje.bin" `
            --ks "$claves\anterior.keystore" --ks-pass pass:android `
            --next-signer --ks "$claves\mandopc.jks" --ks-pass "file:$claves\contrasena.txt" `
            "$raiz\dist\MandoPC.apk"
        if ($LASTEXITCODE -ne 0) { throw 'Fallo la firma' }
        Remove-Item "$raiz\dist\MandoPC.apk.idsig" -ErrorAction SilentlyContinue
        Write-Host 'Firmado con la clave propia.'
    }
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
