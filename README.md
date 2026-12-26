# MandoPC

Controla un PC con Windows desde un móvil Android a través de tu red local: ratón, teclado,
pantalla en vivo, multimedia y apagado. Sin cuentas, sin servidores externos y sin salir de tu
red.

- **Programa de PC:** Rust, con interfaz Slint. Un solo ejecutable de unos 12 MB que vive junto
  al reloj.
- **App Android:** Kotlin y Jetpack Compose. Un APK de unos 1,2 MB.

Versión actual: **PC 2.3.0 · Android 2.3.1** · [Historial de cambios](CHANGELOG.md) · [Protocolo](docs/PROTOCOLO.md)

## Cómo se ve

| Ratón | Teclas | Control | Ajustes |
|---|---|---|---|
| ![Panel táctil y rueda](docs/movil-raton.png) | ![Teclado y atajos](docs/movil-teclas.png) | ![Multimedia y energía](docs/movil-control.png) | ![Ajustes](docs/movil-ajustes.png) |

| PC: en uso | PC: vinculando un móvil |
|---|---|
| ![Ventana del PC](docs/pc-uso.png) | ![Código de vinculación](docs/pc-codigo.png) |
| **PC: quitar un móvil** | **PC: sin conexión** |
| ![Confirmación para quitar](docs/pc-quitar.png) | ![Aviso de error](docs/pc-error.png) |

Las imágenes del PC usan datos de ejemplo.

## Qué hace

### En el móvil

| Apartado | Funciones |
|---|---|
| **Ratón** | Panel táctil, botones izquierdo, medio y derecho, rueda vertical (izquierda o derecha). |
| **Pantalla** | Ver el PC en vivo, tocar para hacer clic, zoom con dos dedos, arrastrar o desplazar, cambiar de monitor y tres calidades. |
| **Teclas** | Teclado del móvil (con autocorrector y emojis), flechas, Esc, Tab, Enter, Inicio, Fin, Borrar, Supr, Ctrl/Alt/Shift/Win, Copiar, Pegar, Deshacer, Alt+Tab, Escritorio y Cerrar ventana. |
| **Control** | Reproducir y pausar, anterior y siguiente, volumen, silencio, atrás y adelante, pantalla completa, bloquear, suspender, reiniciar, apagar y cancelar. |
| **Ajustes** | Velocidad del puntero y de la rueda, lado de la rueda, desplazamiento invertido, clic al tocar, calidad de imagen, vibración, pantalla siempre encendida, conectar al abrir, pedir huella o PIN y olvidar el PC. |

**Gestos del panel táctil**

| Gesto | Acción |
|---|---|
| Tocar | Clic |
| Mantener, o tocar con dos dedos | Clic derecho |
| Tocar y arrastrar | Arrastrar con el botón pulsado |
| Arrastrar dos dedos | Desplazar |

Suspender, reiniciar y apagar piden confirmación. Para apagar hay que **mantener pulsado** y
confirmar; quedan 15 segundos para cancelar.

### En el PC

- Código de vinculación de 8 caracteres, con cuenta atrás de 3 minutos.
- Lista de móviles autorizados; puedes quitar cualquiera y se desconecta al instante.
- Dirección del PC con botón para copiarla.
- Icono junto al reloj, con un punto naranja si hay un móvil conectado, y opción **Iniciar con
  Windows**.
- Aviso de Windows cuando se conecta o se vincula un móvil.

## Requisitos

- Windows 10 u 11 de 64 bits.
- Android 8.0 o posterior.
- PC y móvil en la **misma red local**, marcada como *privada* en Windows.

## Descargar e instalar

Los programas están en **[Releases → última versión](../../releases/latest)**. No hace falta
descargar el código ni ejecutar scripts.

### PC (Windows)

1. Descarga **`mandopc.exe`** y ábrelo.
2. Responde **Sí** a «¿Instalar MandoPC en este PC?» y acepta el permiso de administrador.

Se copia a `Archivos de programa`, se permite en el cortafuegos solo para tu red local, aparece
en el menú Inicio y se abre con Windows. El ejecutable no está firmado, así que Windows puede
mostrar «Windows protegió su PC»: pulsa **Más información → Ejecutar de todas formas**.

- **Actualizar:** abre el `mandopc.exe` nuevo y acepta la actualización.
- **Desinstalar:** *Configuración → Aplicaciones → Aplicaciones instaladas → MandoPC*.

### Móvil (Android)

1. En el teléfono, descarga **`MandoPC.apk`** de la misma página y ábrelo.
2. Permite instalar desde el navegador cuando Android lo pida.

Para actualizar, instala el APK nuevo encima: se conserva la vinculación.

## Primer uso

1. En el PC abre MandoPC y pulsa **Generar código** (la primera vez aparece solo).
2. En el móvil elige tu PC (o escribe su dirección IP).
3. Escribe el código y pulsa **Vincular y conectar**.

Desde entonces la app se conecta sola. Cerrar la ventana del PC no lo detiene: sigue junto al
reloj.

## Si algo falla

| Problema | Qué revisar |
|---|---|
| El móvil no encuentra el PC | Misma red WiFi, red *privada* en Windows y MandoPC abierto. Prueba escribiendo la IP. |
| «Código incorrecto o caducado» | Genera otro. Cada código sirve una vez y se anula tras cinco fallos. |
| «En esa dirección hay otro equipo» | Estás en otra red o el PC cambió de dirección: la app lo busca sola. Si reinstalaste Windows o borraste `%APPDATA%\MandoPC`, vincula de nuevo. |
| No responde en una ventana concreta | Windows impide controlar ventanas de administrador, avisos de UAC y la pantalla de bloqueo. |
| El puntero va a tirones | Usa la banda de 5 GHz del WiFi y acerca el teléfono al router. La app ya pide al teléfono que no ahorre energía mientras está abierta. |

## Seguridad

- Todo viaja cifrado con TLS. Al vincular, el móvil guarda la huella del certificado del PC y
  después solo acepta ese.
- El código de vinculación **no se envía**: ambos lados demuestran que lo conocen, con una clave
  ligada al certificado, por lo que un intermediario no puede aprovecharlo.
- El PC guarda solo el *hash* del acceso de cada móvil, en `%APPDATA%\MandoPC`.
- Solo se aceptan direcciones de red local y se rechazan las conexiones de páginas web.
- Al cortarse la conexión se sueltan los botones que estuvieran pulsados.
- El cortafuegos lo permite solo en redes privadas y lo bloquea en las públicas.
- **Un móvil vinculado controla el PC por completo.** Activa **Pedir huella o PIN al abrir** en los
  ajustes de la app y, si pierdes el teléfono, quítalo en el PC.
- Para informar de un fallo de seguridad, consulta [SECURITY.md](SECURITY.md).

## Límites

- No funciona desde internet, a propósito. Con una VPN como Tailscale habría que permitirla en el
  cortafuegos, porque el programa solo abre la red local.
- La pantalla se envía como imágenes JPEG de las zonas que cambian: va bien para el escritorio,
  no para vídeo ni juegos. No se transmite el sonido.
- Ni el ejecutable de Windows ni la app están en tiendas: el sistema pedirá confirmación al instalar.

## Compilar

Se necesita:

- [Rust](https://rustup.rs) estable con las herramientas de C++ de Visual Studio.
- JDK 17 y Android SDK 35 (variable `ANDROID_HOME`, o `C:\Android\Sdk`).

```powershell
.\scripts\compilar-pc.ps1
```

```powershell
.\scripts\compilar-android.ps1
```

Los resultados quedan en `dist\`.

## Estructura

| Carpeta | Contenido |
|---|---|
| `core/` | Protocolo, cifrado de la vinculación y cliente de referencia (Rust). |
| `pc/` | Servidor, captura de pantalla (DXGI con respaldo GDI), ratón y teclado, ventana (Slint). |
| `android/` | App del móvil (Kotlin, Compose). `net/Protocol.kt` debe coincidir con `core/`. |
| `docs/` | Capturas y descripción del protocolo. |
| `scripts/` | Compilación (solo para desarrollar). |

## Pruebas

Las pruebas automáticas **no mueven el ratón ni escriben** en el PC.

```powershell
cargo test
```

| Orden | Qué comprueba |
|---|---|
| `cargo test` | Protocolo, cifrado, compresión y el servidor completo con un cliente real y entrada simulada. |
| `.\scripts\compilar-android.ps1` | Gestos, mensajes y fotogramas de la app. |
| `cargo run -p mandopc --example ensayo -- ensayo 47830` | Servidor que solo anota las órdenes. Con él en marcha, define `$env:MANDOPC_CODE` con el código que imprime y ejecuta `.\scripts\compilar-android.ps1` para probar la app contra él. |
| `cargo run -p mandopc --example vista -- docs` | Dibuja la ventana del PC en cada estado. |
| `cargo test --release -p mandopc --test real_screen -- --ignored --nocapture` | Mide la captura real (solo lee la pantalla). |

Variables para pruebas: `MANDOPC_DATA` cambia la carpeta de datos y `MANDOPC_LOCAL=1` abre una
instancia aparte que solo acepta conexiones desde el propio PC.

## Licencias

Repositorio público para consulta; todos los derechos reservados (no incluye licencia de uso, copia
ni redistribución del código). Las licencias de los componentes usados están en
[LICENCIAS-DE-TERCEROS.txt](LICENCIAS-DE-TERCEROS.txt).

La ventana del PC está hecha con [Slint](https://slint.dev), bajo su licencia libre de regalías:

[![Hecho con Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)
