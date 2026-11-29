# Instala MandoPC en este PC. Ejecutar desde una PowerShell del menu Inicio
# (pedira permiso de administrador para el cortafuegos).
#   .\instalar-pc.ps1               instala y abre
#   .\instalar-pc.ps1 -Desinstalar  lo quita (conserva los moviles vinculados)
param(
    [switch]$Desinstalar,
    # Uso interno: marca la ventana ya abierta como administrador.
    [switch]$Elevado
)

$ErrorActionPreference = 'Stop'

# Debe ser la enumeracion: con el texto 'Administrator' Windows busca un grupo con ese
# nombre, que en espanol no existe.
$identidad = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
$admin = $identidad.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) {
    # Se pide permiso una sola vez: nunca se vuelve a relanzar desde la ventana elevada.
    if ($Elevado) {
        Write-Host 'No se obtuvieron permisos de administrador. No se cambio nada.' -ForegroundColor Red
        Read-Host 'Pulsa Enter para cerrar'
        exit 1
    }
    $argumentos = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -Elevado"
    if ($Desinstalar) { $argumentos += ' -Desinstalar' }
    Start-Process powershell -Verb RunAs -ArgumentList $argumentos
    Write-Host 'La instalacion continua en la ventana de administrador.'
    return
}

# La ventana elevada espera antes de cerrarse para que se pueda leer el resultado.
function Wait-Cierre { if ($Elevado) { Read-Host 'Pulsa Enter para cerrar' | Out-Null } }
trap {
    Write-Host "Error: $_" -ForegroundColor Red
    Wait-Cierre
    exit 1
}

$destino = "$env:ProgramFiles\MandoPC"
$programa = "$destino\mandopc.exe"
$acceso = "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\MandoPC.lnk"
$inicio = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'

Get-Process mandopc -ErrorAction SilentlyContinue | Stop-Process -Force
Get-NetFirewallRule -DisplayName 'MandoPC*' -ErrorAction SilentlyContinue | Remove-NetFirewallRule

if ($Desinstalar) {
    Start-Sleep -Milliseconds 500
    Remove-ItemProperty $inicio -Name MandoPC -ErrorAction SilentlyContinue
    Remove-Item $acceso -ErrorAction SilentlyContinue
    if (Test-Path $destino) { Remove-Item $destino -Recurse -Force }
    Write-Host 'MandoPC desinstalado.'
    Wait-Cierre
    return
}

$origen = "$PSScriptRoot\dist\mandopc.exe"
if (-not (Test-Path $origen)) { throw "No existe $origen. Compila antes con: .\compilar-pc.ps1" }
Start-Sleep -Milliseconds 500
New-Item -ItemType Directory -Force $destino | Out-Null
Copy-Item $origen $programa -Force

# Quita reglas que Windows haya creado solo (por ejemplo un bloqueo al cancelar su aviso).
Get-NetFirewallApplicationFilter -Program $programa -ErrorAction SilentlyContinue |
    Get-NetFirewallRule -ErrorAction SilentlyContinue | Remove-NetFirewallRule
# Solo la red local y solo en redes marcadas como privadas.
New-NetFirewallRule -ErrorAction Stop -DisplayName 'MandoPC (control)' -Direction Inbound -Action Allow -Program $programa `
    -Protocol TCP -LocalPort 47820 -Profile Private -RemoteAddress LocalSubnet | Out-Null
New-NetFirewallRule -ErrorAction Stop -DisplayName 'MandoPC (busqueda)' -Direction Inbound -Action Allow -Program $programa `
    -Protocol UDP -LocalPort 47821 -Profile Private | Out-Null

$enlace = (New-Object -ComObject WScript.Shell).CreateShortcut($acceso)
$enlace.TargetPath = $programa
$enlace.Save()
Set-ItemProperty $inicio -Name MandoPC -Value "`"$programa`" --background"

# Se abre a traves del Explorador para que NO quede con permisos de administrador.
Start-Process explorer.exe "`"$programa`""

$publicas = Get-NetConnectionProfile | Where-Object NetworkCategory -eq 'Public'
if ($publicas) { Write-Warning "La red '$($publicas[0].Name)' es publica: el movil no podra entrar. Marcala como privada en Configuracion > Red." }
Write-Host 'MandoPC instalado. Se abrira con Windows; puedes desactivarlo en su ventana.'
Wait-Cierre
