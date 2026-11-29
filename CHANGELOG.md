# Historial de cambios

El proyecto nació el 28 de noviembre de 2026. Las versiones anteriores a la 2.1.0 se
desarrollaron antes de crear el repositorio: se describen aquí, pero no tienen commits propios.

## 2.2.0 — 2026-11-29

### Puntero fluido

- La app enviaba los movimientos con la espera de red activada (algoritmo de Nagle): llegaban al
  PC a ráfagas. Ahora salen al instante.
- Mientras controlas el PC, la app pide al teléfono que el Wi-Fi no ahorre energía.
- Los toques se leen a la frecuencia del panel, sin agruparlos por fotograma.
- Medido en un Pixel 9 Pro (una prueba de 8 segundos antes y otra después): la respuesta de red
  pasó de 33 ms a 3 ms de mediana y el puntero, de 84 a 200 movimientos por segundo, con 6 parones
  de más de 50 ms frente a 33. Siguen existiendo picos sueltos propios del WiFi.

### Instalación sin scripts

- `mandopc.exe` se instala, actualiza y desinstala solo.
- Aparece en «Aplicaciones instaladas» de Windows.
- Se eliminan los scripts de instalación y de vinculación; los de compilar pasan a `scripts/`.

## 2.1.0 — 2026-11-29

### Programa de PC

- Ventana rediseñada (760×540) con barra de título propia y esquinas redondeadas.
- Cabecera con el nombre del PC, su estado y su dirección con botón **Copiar**.
- Vinculación guiada en tres pasos; el código se muestra en casillas con barra de caducidad y se
  puede **cancelar**.
- Lista de móviles con confirmación dentro de la misma tarjeta antes de quitar uno.
- Pantalla de error cuando no se puede abrir el puerto o no hay red; se recupera sola al volver
  la red.
- Botones e interruptor utilizables con teclado y anunciados a lectores de pantalla.

### Proyecto

- Primer repositorio, con documentación, capturas y descripción del protocolo.

## 2.0.0 — 2026-11-28

### App Android reescrita en Kotlin y Jetpack Compose

- Diseño «Consola»: cinco apartados, rueda lateral y botones grandes.
- Nuevo apartado **Ajustes**: velocidad del puntero y de la rueda, lado de la rueda, desplazamiento
  invertido, clic al tocar, vibración, pantalla encendida y conexión automática.
- Gestos de dos dedos nativos: desplazar, clic derecho y zoom.
- Apagado manteniendo pulsado y con confirmación; botón permanente para cancelarlo.
- El APK pasa de 15,5 MB a 1,2 MB.
- Actualizar desde la 1.0.0 conserva la vinculación.

### Correcciones durante las pruebas en el teléfono

- Dos iconos se dibujaban incompletos.
- Parte del texto de Ajustes no se veía sobre el fondo oscuro.
- Con el teclado abierto quedaban teclas tapadas.

## 1.0.0 — 2026-11-28

Primera versión, con el PC y la app Android en Rust (Slint).

- Control de ratón, teclado, multimedia y energía.
- Pantalla en vivo por zonas cambiadas; unos 12 ms por fotograma en un monitor 1080p.
- Vinculación por código, conexión cifrada con huella fijada y búsqueda del PC en la red.
- Instalador para Windows y script para vincular el móvil.

### Correcciones

- El instalador abría ventanas de PowerShell sin parar en Windows en español: comprobaba mal los
  permisos de administrador.
- La app Android se cerraba al abrirse: el motor gráfico pedía una función que faltaba en las
  herramientas de compilación. (La versión en Kotlin ya no usa ese motor.)
