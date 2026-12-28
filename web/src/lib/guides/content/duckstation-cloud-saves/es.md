---
title: "DuckStation en la nube: sincroniza PS1 (PC y Deck)"
description: "DuckStation no tiene nube propia. Sincroniza tarjetas de memoria de PS1 entre PC y Steam Deck automáticamente con historial: rutas, tipos de tarjeta y trampas."
order: 16.5
updated: 2026-12-28
---

DuckStation no sincroniza partidas por sí solo: tus tarjetas de memoria de PS1 viven en una carpeta local de la máquina donde jugaste. [Hoard](/download) añade sincronización automática en la nube e historial de versiones encima. Cada vez que DuckStation escribe en una tarjeta, copia tu carpeta `memcards`, baja las tarjetas nuevas a tus otros PC y a la Steam Deck y guarda cada versión anterior para que un mal guardado no arruine una partida.

## Dónde guarda DuckStation tus partidas

DuckStation guarda las tarjetas de memoria de PlayStation 1 (archivos `.mcd`) en una carpeta `memcards`:

- **Windows:** `%LOCALAPPDATA%\DuckStation\memcards`. Las instalaciones antiguas usan `Documents\DuckStation\memcards`, y las portables guardan `memcards` junto al ejecutable.
- **Linux:** `~/.local/share/duckstation/memcards`.
- **Steam Deck (Flatpak):** `~/.var/app/org.duckstation.DuckStation/data/duckstation/memcards` (algunas versiones antiguas usan `config/duckstation/memcards`). Con EmuDeck, `~/Emulation/saves/duckstation` enlaza ahí.
- **macOS:** `~/Library/Application Support/DuckStation/memcards`.

En **Settings → Folders** dentro de DuckStation puedes confirmar la ruta exacta. Hoard detecta automáticamente las carpetas de Windows, Linux y el Flatpak de Steam Deck; en macOS o en una versión portable, señálale `memcards` una sola vez.

## Tarjeta por juego frente a tarjeta compartida

En **Settings → Memory Cards**, DuckStation te deja elegir cómo funciona la ranura 1:

- **Separate Card Per Game (Title) (recomendado):** crea un archivo `.mcd` por cada código de juego, como `SLUS-00707_1.mcd`. Solo cambia el archivo del juego al que jugaste, así que las subidas son mínimas y el historial muestra qué título cambió.
- **Shared Card:** mete todos los juegos en un único `shared_card_1.mcd` (128 KB). Guardar en cualquier juego reescribe el archivo entero.

Elijas el modo que elijas, **usa la misma opción en todas las máquinas**. Si el sobremesa usa tarjeta por juego y la Steam Deck usa tarjeta compartida, cada equipo busca un nombre de archivo distinto y verá la tarjeta vacía.

## Cómo funciona la sincronización día a día

Juegas en el PC y guardas en el juego. En cuanto `memcards` deja de cambiar, Hoard sube los archivos `.mcd` modificados, comprimidos y verificados con SHA-256. Al encender la Steam Deck con conexión, Hoard descarga las tarjetas más recientes antes de que abras el emulador. No hace falta tener los dos equipos encendidos a la vez. ¿Prefieres que Hoard copie solo al cerrar el juego, como mucho cada 10 minutos o solo cuando tú se lo pidas? [Elige cuándo copia Hoard](/guides/back-up-game-saves#elige-cuando-copia-hoard).

Si usas Decky Loader en la Deck, [el plugin de Decky de Hoard](/download#decky) te deja copiar, restaurar cualquier versión o pausarlo sin salir del modo Juego, y te avisa cuando una partida sube o baja.

## Trampas que conviene evitar

- **Cierra DuckStation, no solo el juego.** La última escritura puede llegar al salir, y Hoard nunca cambia una tarjeta mientras el emulador sigue abierto. Suspender la Steam Deck deja el proceso abierto, así que cierra DuckStation antes de cambiar de equipo.
- **Misma región de disco.** Las imágenes NTSC-U (`SLUS`/`SCUS`), PAL (`SLES`/`SCES`) y NTSC-J (`SLPS`/`SCPS`) tienen seriales distintos y no cargan entre sí tarjetas por juego.
- **Los save states se rompen al actualizar.** Los archivos de `savestates/` dependen de la versión exacta de DuckStation. Hoard sincroniza las tarjetas reales por defecto; si quieres estados, añade `savestates/` a mano y mantén la misma versión en todos los equipos.

## Cómo configurarlo

1. [Instala Hoard](/download) en tu PC y Steam Deck e inicia sesión en Hoard One Free (2 GB y 3 dispositivos sin tarjeta), o apúntalo a [tu propio servidor](/guides/self-host-hoard).
2. Abre la **Colección** y mira que esté DuckStation. Si no está, o usas una versión portable, añádelo en **Ajustes → Detección → Vigilar a mano**, en **Emulador**, y señala tu carpeta `memcards`.
3. Comprueba que ambas máquinas usan el mismo tipo de tarjeta en DuckStation.
4. Juega, guarda dentro del juego y cierra DuckStation. La primera versión aparece sola en el historial.

## Hoard One o tu propio servidor

Hoard es gratis y de código abierto (AGPL-3.0). **Hoard One** es nuestro servidor gestionado en la UE, gratis con 2 GB y 3 dispositivos. Si prefieres quedártelo en casa, ejecuta `hoard-server` en un PC, NAS o Raspberry Pi: sin cuenta con nosotros, sin telemetría hacia nosotros y sin cuotas nuestras. Ver [cómo autoalojar Hoard](/guides/self-host-hoard) o [sincronizar partidas de emuladores](/guides/back-up-emulator-saves).

<!-- faq -->

## Preguntas frecuentes

### ¿DuckStation tiene partidas en la nube integradas?

No. DuckStation guarda las tarjetas de PS1 en una carpeta local `memcards` y no sincroniza entre dispositivos. Hoard vigila esa carpeta y la sincroniza automáticamente con historial completo.

### ¿Puedo sincronizar partidas de DuckStation entre Windows y Steam Deck?

Sí. Hoard detecta DuckStation en Windows (`%LOCALAPPDATA%` y `Documents`) y en las rutas de Flatpak o EmuDeck de la Steam Deck, unificándolas en un mismo historial.

### ¿Conviene usar tarjeta por juego o tarjeta compartida para sincronizar?

Tarjeta por juego (Separate Card Per Game): cada juego tiene su propio `.mcd` y las versiones quedan separadas por título. Solo asegúrate de usar el mismo ajuste en todos los equipos.

### ¿Hoard sincroniza los save states de DuckStation?

No por defecto, porque los estados pueden dejar de cargar tras actualizar el emulador. Si los quieres, añade la carpeta `savestates` a mano y usa la misma versión de DuckStation en todos los equipos.

### ¿Funciona con DuckStation en Android?

Todavía no. Hoard funciona actualmente en Windows, macOS, Linux y Steam Deck.
