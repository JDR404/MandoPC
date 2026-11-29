# Vincula el movil con este PC (depuracion inalambrica), instala MandoPC y lo abre.
# Deja abierta en el movil: Depuracion inalambrica > Vincular dispositivo con codigo.
$adb = if ($env:ANDROID_HOME) { "$env:ANDROID_HOME\platform-tools\adb.exe" } else { 'C:\Android\Sdk\platform-tools\adb.exe' }
$apk = "$PSScriptRoot\dist\MandoPC.apk"
if (-not (Test-Path $adb)) { Write-Host "No existe $adb" -ForegroundColor Red; return }
if (-not (Test-Path $apk)) { Write-Host 'Falta el APK. Ejecuta antes .\compilar-android.ps1' -ForegroundColor Red; return }

# El puerto de vinculacion cambia cada vez: se busca solo.
function Find-Servicio([string]$tipo, [string]$ip, [int]$segundos) {
    $fin = (Get-Date).AddSeconds($segundos)
    do {
        foreach ($linea in (& $adb mdns services)) {
            if ($linea -match "$tipo\S*\s+(\d+\.\d+\.\d+\.\d+):(\d+)" -and (-not $ip -or $Matches[1] -eq $ip)) {
                return [pscustomobject]@{ Ip = $Matches[1]; Destino = "$($Matches[1]):$($Matches[2])" }
            }
        }
        Start-Sleep -Seconds 2
    } while ((Get-Date) -lt $fin)
}

Write-Host 'En el movil abre: Depuracion inalambrica > Vincular dispositivo con codigo de vinculacion.'
Write-Host 'Esperando esa pantalla (hasta 2 minutos)...'
$vincular = Find-Servicio '_adb-tls-pairing' $null 120
if (-not $vincular) { Write-Host 'No aparecio. Comprueba que el movil esta en la misma red WiFi.' -ForegroundColor Red; return }

Write-Host "Movil encontrado en $($vincular.Destino). Escribe el codigo de 6 digitos que muestra:" -ForegroundColor Cyan
& $adb pair $vincular.Destino
if ($LASTEXITCODE -ne 0) { Write-Host 'No se pudo vincular. Abre de nuevo la pantalla del codigo y repite.' -ForegroundColor Red; return }

Write-Host 'Vinculado. Conectando...'
$conexion = Find-Servicio '_adb-tls-connect' $vincular.Ip 30
if (-not $conexion) { Write-Host 'Vinculado, pero no anuncia el puerto. Apaga y enciende la depuracion inalambrica.' -ForegroundColor Red; return }
& $adb connect $conexion.Destino

& $adb -s $conexion.Destino install -r $apk
if ($LASTEXITCODE -ne 0) { Write-Host 'La instalacion fallo.' -ForegroundColor Red; return }
& $adb -s $conexion.Destino shell am start -n dev.mandopc/.MainActivity
Write-Host 'Listo: MandoPC instalado y abierto en el movil.' -ForegroundColor Green
