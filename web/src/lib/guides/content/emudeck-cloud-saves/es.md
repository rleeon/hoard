---
title: "EmuDeck en la nube: sincroniza emuladores (Deck y PC)"
description: "Sincroniza las partidas de EmuDeck entre Steam Deck y PC automáticamente con historial: rutas de ~/Emulation/saves, plugin de Decky y configuración."
order: 14.5
updated: 2026-12-28
---

EmuDeck instala tus emuladores en la Steam Deck y agrupa sus carpetas de guardado bajo `~/Emulation/saves/`, pero mantener esas partidas sincronizadas con un PC Windows o Linux —y con historial de versiones por si una tarjeta de memoria se corrompe— es otro trabajo. [Hoard](/download) copia y sincroniza tus emuladores de EmuDeck automáticamente en segundo plano desde el modo Juego, cuenta con un [plugin para Decky Loader](/download#decky) y empareja las carpetas de la Deck con los mismos emuladores en tu sobremesa.

## Cómo organiza EmuDeck las partidas

EmuDeck crea una carpeta por emulador dentro de `~/Emulation/saves/` (o `<microSD>/Emulation/saves/` si lo instalaste en tarjeta SD). Por debajo, la mayoría son enlaces simbólicos hacia el Flatpak de cada emulador (`~/.var/app/<id>/...`), mientras que RetroArch guarda directamente en `~/Emulation/saves/retroarch/saves`.

Rutas habituales de EmuDeck:

- **RetroArch:** `~/Emulation/saves/retroarch/saves` (y `states` para save states)
- **PCSX2 (PS2):** `~/Emulation/saves/pcsx2/saves`
- **Dolphin (GameCube / Wii):** `~/Emulation/saves/dolphin/GC` y `Wii`
- **DuckStation (PS1):** `~/Emulation/saves/duckstation/saves`
- **PPSSPP (PSP):** `~/Emulation/saves/ppsspp/saves`
- **RPCS3 (PS3):** `~/Emulation/saves/rpcs3/saves`
- **Cemu (Wii U):** `~/Emulation/saves/cemu/saves`

## Copiar a mano las partidas de EmuDeck

Copiar `~/Emulation/saves` a un USB parece una copia de seguridad, pero puede no serlo: donde la carpeta es un enlace, puedes acabar copiando el enlace y no las partidas que hay detrás. La propia wiki de EmuDeck lo advierte.

Para llevarte los ficheros de verdad, cierra los emuladores, pasa al **modo Escritorio**, abre Konsole y crea un archivo que siga los enlaces:

```
tar -chzf ~/emudeck-saves.tar.gz -C ~/Emulation saves
```

La `h` es la que sigue los enlaces. Si tienes EmuDeck en una tarjeta microSD, cambia `~/Emulation` por la carpeta de la tarjeta. Un aviso de fichero no encontrado suele ser un enlace a un emulador que no tienes instalado, y el resto se copia igual. Después lleva `emudeck-saves.tar.gz` a algún sitio que no sea la Deck.

Eso te da una copia de un día. Para tener una versión nueva cada vez que guardas, deja que lo haga Hoard. ¿Prefieres que Hoard copie solo al cerrar el juego, como mucho cada 10 minutos o solo cuando tú se lo pidas? [Elige cuándo copia Hoard](/guides/back-up-game-saves#elige-cuando-copia-hoard).

## EmuDeck CloudSync frente a Hoard

EmuDeck trae su propio CloudSync basado en Rclone contra Google Drive, OneDrive o Dropbox. Sirve si solo quieres un espejo en tu nube, pero tiene dos límites claros:

- **Solo la última copia.** Si se sube una tarjeta corrupta o una partida equivocada, pisa la buena en tu otro equipo sin historial al que volver.
- **Rutas distintas entre PC y Deck.** La Steam Deck usa Flatpak/EmuDeck mientras Windows usa `Documents` o `%APPDATA%` por emulador.

Hoard incluye 21 presets de emuladores en Windows, Linux, macOS y Steam Deck (Flatpak y EmuDeck), empareja la carpeta de la Deck con la del PC para cada emulador, guarda **todas las versiones deduplicadas por hash** y verifica cada archivo con SHA-256.

## Configurar Hoard con EmuDeck y Decky

1. En la Steam Deck pasa a **Modo Escritorio**, entra en [la página de descarga](/download) y ejecuta **Hoard Setup** para Linux. Se instala en tu carpeta de usuario, así que las actualizaciones de SteamOS no lo borran.
2. Inicia sesión en **Hoard One Free** (2 GB y 3 dispositivos sin tarjeta) o conecta [tu propio servidor](/guides/self-host-hoard).
3. Abre la **Colección**. Hoard detecta automáticamente los emuladores instalados (RetroArch, PCSX2, Dolphin, DuckStation, PPSSPP, RPCS3, Cemu, Ryujinx y más). Si EmuDeck vive en una microSD, añade la carpeta de cada emulador una sola vez en **Ajustes → Detección → Vigilar a mano**.
4. Opcional: si usas Decky Loader, instala [el plugin de Decky de Hoard](/download#decky) para copiar, restaurar cualquier versión, pausar y buscar juegos nuevos sin salir del modo Juego, con un aviso cada vez que una partida se sube, se restaura o falla.
5. Instala Hoard en tu PC Windows o Linux con la misma cuenta y activa los mismos emuladores.
6. Vuelve al modo Juego. `hoardd` funciona en segundo plano sin ninguna ventana abierta.

## Errores que conviene evitar

- **No uses dos sincronizadores en la misma carpeta.** Si pasas a Hoard, desactiva el CloudSync de EmuDeck en esos emuladores para que no se pisen entre sí.
- **Añade la carpeta que contiene las partidas, no la de encima.** `~/Emulation/saves/retroarch` solo tiene enlaces, y Hoard no sigue los enlaces de dentro de una carpeta. Añade `~/Emulation/saves/retroarch/saves`. Lo que Hoard detecta solo ya apunta al sitio correcto.
- **Cierra el emulador antes de cambiar de equipo.** Suspender la Deck deja el proceso abierto; cierra el emulador para que Hoard suba la copia de cierre.
- **Alinea el tipo de tarjeta de memoria.** Usa el mismo formato en PC y Deck (tarjetas carpeta en [PCSX2](/guides/pcsx2-cloud-saves), carpetas GCI en [Dolphin](/guides/dolphin-cloud-saves) o tarjeta por juego en [DuckStation](/guides/duckstation-cloud-saves)).
- **Tarjetas microSD:** si la tarjeta no está insertada, Hoard espera sin escribir en una ruta vacía.

## Hoard One o tu propio servidor

Hoard es gratis y de código abierto (AGPL-3.0). Puedes usar **Hoard One** (alojado en la UE, gratis con 2 GB y 3 dispositivos) o ejecutar `hoard-server` en tu PC, NAS o Raspberry Pi sin cuenta con nosotros, sin telemetría hacia nosotros y sin cuotas nuestras. Ver [cómo autoalojar Hoard](/guides/self-host-hoard) o la [guía de Steam Deck y PC](/guides/sync-saves-steam-deck-pc).

<!-- faq -->

## Preguntas frecuentes

### ¿Hoard funciona con EmuDeck en una tarjeta microSD?

Sí. Si EmuDeck guarda `Emulation/saves` en tu microSD, añade esas carpetas una vez en Hoard. Si sacas la tarjeta, Hoard pausa esa sincronización hasta que vuelva a estar montada.

### ¿Hoard tiene plugin de Decky Loader para el modo Juego?

Sí. El motor ya sincroniza en modo Juego sin plugin, y [el plugin de Decky de Hoard](/download#decky) añade tu lista de juegos con el estado de cada uno: copiar, restaurar cualquier versión, pausar, buscar nuevos y recibir un aviso con cada subida, restauración o error.

### ¿Puedo sincronizar EmuDeck con emuladores independientes en Windows?

Sí. Hoard enlaza cada emulador entre Steam Deck (EmuDeck/Flatpak) y Windows (`Documents`, `%APPDATA%` o `%LOCALAPPDATA%`) aunque las rutas sean totalmente distintas.

### ¿Debo dejar activado EmuDeck CloudSync junto con Hoard?

No. Usa una sola herramienta de sincronización por carpeta para evitar que dos programas sobrescriban los mismos archivos a la vez.

### ¿Hoard sincroniza los save states de EmuDeck?

Por defecto sincroniza partidas y tarjetas de memoria reales, porque los estados se rompen al cambiar de versión. Para RetroArch existe un preset específico de estados, y en el resto puedes añadir la carpeta de estados a mano si usas la misma versión en ambos equipos.
