# Protocolo de MandoPC

La referencia es `core/src` (Rust); `android/app/src/main/java/dev/mandopc/net` debe coincidir.

## Puertos

| Puerto | Uso |
|---|---|
| TCP 47820 | WebSocket sobre TLS en `/ws`. |
| UDP 47821 | Búsqueda en la red local. |

## Búsqueda

El móvil difunde `MANDOPC?1`. Cada PC responde:

```json
{"app":"mandopc","name":"MI-PC","port":47820,"fp":"<SHA-256 del certificado en hexadecimal>"}
```

## Conexión y vinculación

1. El PC envía `{"t":"hello","name":…,"nonce":…,"version":…}`.
2. El móvil responde con una de estas dos:
   - **Vincular:** `{"t":"pair","device":…,"nonce":…,"proof":…}`
   - **Entrar:** `{"t":"auth","id":…,"token":…}`
3. Al vincular, el PC contesta `{"t":"paired","id":…,"token":…,"proof":…}`.
4. Después envía `{"t":"ready","name":…,"monitors":[{"w":1920,"h":1080}]}`, o
   `{"t":"error","code":"pair"|"auth"}` y cierra.

Pruebas de la vinculación:

```text
clave  = PBKDF2-HMAC-SHA256(código, sal = SHA-256 del certificado, 200 000 vueltas, 32 bytes)
prueba = HMAC-SHA256(clave, "client" | "server" + "|" + nonce_pc + "|" + nonce_móvil)   (hex)
```

El móvil no guarda nada si la prueba `server` no coincide. El código usa
`ABCDEFGHJKMNPQRSTUVWXYZ23456789`, dura 3 minutos, sirve una vez y se anula tras cinco fallos.

## Órdenes (móvil → PC)

| `t` | Campos |
|---|---|
| `move` | `dx`, `dy` |
| `scroll` | `dx`, `dy` en unidades de rueda de Windows (120 = una muesca) |
| `point` | `m` (monitor), `x`, `y` de 0 a 1 |
| `button` | `b`: `left`, `right`, `middle` · `a`: `down`, `up`, `click`, `double` |
| `text` | `s` (hasta 4000 caracteres) |
| `key` | `k` (nombre o un carácter), `mods`: 1 Ctrl, 2 Alt, 4 Shift, 8 Win |
| `media` | `k`: `playpause`, `next`, `prev`, `stop`, `mute`, `volup`, `voldown` |
| `power` | `a`: `lock`, `sleep`, `shutdown`, `restart`, `cancel` |
| `screen` | `view`: `{monitor,width,quality,fps}`, o `null` para detener |
| `ack` | Confirma un fotograma pintado |

El móvil tiene 8 segundos para identificarse. Hay un máximo de 4 conexiones sin identificar por
dirección y 32 en total: al pasarse se corta la más antigua. Cada móvil tiene una sola sesión.

Si el PC no recibe nada (ni latidos) durante 25 segundos, cierra la conexión.

## Avisos (PC → móvil)

| `t` | Campos |
|---|---|
| `cursor` | `x`, `y` de 0 a 1, `visible` |
| `notice` | `msg` |
| `monitors` | `monitors`: lista nueva, si cambia con la sesión abierta |

## Fotogramas (binario, PC → móvil)

Enteros en *little-endian*.

| Bytes | Contenido |
|---|---|
| 1 | Tipo, siempre `1` |
| 1 | `1` si los rectángulos cubren toda la imagen |
| 2 + 2 | Ancho y alto de la imagen |
| 2 | Número de rectángulos |
| por rectángulo | `x`, `y`, `ancho`, `alto` (2 bytes cada uno), longitud (4) y el JPEG |

El PC no envía más de dos fotogramas sin confirmar.
