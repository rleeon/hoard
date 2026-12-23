---
title: "Partidas de GTA 6: ubicación y backup en PC, PS5 y Xbox"
description: "Dónde se guardan las partidas de GTA 6 en PS5 y Xbox, rutas esperadas en PC y cómo hacer copia y sync de cualquier carpeta personalizada en PC con Hoard."
order: 25
updated: 2026-12-23
---

GTA 6 es de momento **solo de consola (PS5 y Xbox Series X|S)**, sin fecha oficial de lanzamiento en PC anunciada por Rockstar. En consola las partidas viven dentro del sistema cerrado de la máquina y su nube, no en una carpeta que puedas abrir. Aquí tienes dónde se guardan en consola, dónde es más probable que guarden en PC según los lanzamientos recientes de Rockstar y cómo respaldar y sincronizar automáticamente **cualquier carpeta de guardado de PC independiente, no listada o personalizada** con [Hoard](/download) para que un fallo o cierre brusco no arruine tu partida.

## Dónde guarda GTA 6 las partidas en consola

- **PS5:** en el almacenamiento interno de la consola. Con PlayStation Plus, la PS5 también sube las partidas automáticamente a su nube. Sin suscripción, la única copia está en la propia consola.
- **Xbox Series X|S:** en la consola, sincronizadas automáticamente con la nube de Xbox bajo tu cuenta de Microsoft, sin necesidad de suscripción.

Ninguna de las dos se puede abrir como carpeta desde un PC. La PS5 permite hacer una copia completa de la consola en un USB (partidas incluidas), pero solo puede restaurarse en una PS5.

## Dónde estarán probablemente las partidas de GTA 6 en PC

Los títulos recientes de Rockstar en PC siguen todos el mismo esquema bajo `Documents\Rockstar Games`:

- **GTA V Legacy:** `%USERPROFILE%\Documents\Rockstar Games\GTA V\Profiles\<ID de perfil>`
- **GTA V Enhanced:** `%USERPROFILE%\Documents\Rockstar Games\GTAV Enhanced\Profiles\<ID de perfil>`
- **Red Dead Redemption 2:** `%USERPROFILE%\Documents\Rockstar Games\Red Dead Redemption 2\Profiles\<ID de perfil>`

Cada cuenta crea su propia subcarpeta dentro de `Profiles\<ID de perfil>`. Por precedente, una versión oficial de PC usaría `Documents\Rockstar Games\<nombre del juego>\Profiles\<ID de perfil>`, aunque **esa ruta aún no está confirmada oficialmente** y actualizaremos esta página en cuanto salga en PC.

Ojo con OneDrive: si Windows redirige `Documentos` a OneDrive, la carpeta `Rockstar Games` se mueve a `%USERPROFILE%\OneDrive\Documents\Rockstar Games` y OneDrive puede bloquear o pisar partidas mientras juegas. Ver [OneDrive y las partidas guardadas](/guides/onedrive-game-saves).

## Cómo hacer backup y sincronizar partidas de GTA 6 en PC (cualquier instalación o carpeta)

Hoard no depende de Steam Cloud, del Rockstar Games Launcher ni de que un juego ya exista en la base de datos comunitaria. Trabaja directamente sobre **carpetas locales en disco**, así que puede respaldar y sincronizar al instante cualquier instalación de PC independiente, fuera de Steam o con ruta personalizada.

Para proteger una carpeta de PC no listada o personalizada:

1. **Encuentra la carpeta real de guardado.** Revisa `Documents\Rockstar Games`, `%APPDATA%`, `%LOCALAPPDATA%`, `%USERPROFILE%\Saved Games` o la propia carpeta de instalación del juego. La forma más rápida de confirmarlo es guardar en el juego, salir y buscar `datemodified:today` en el Explorador dentro de `C:\Users\<tu usuario>` (o `find ~ -type f -mmin -5 -not -path '*/.cache/*'` en Linux y Steam Deck). Ver [dónde se guardan las partidas en PC](/guides/where-are-pc-game-saves-stored).
2. **Añade la carpeta a mano en Hoard.** [Descarga Hoard](/download) (Windows, Linux, macOS o Steam Deck), inicia sesión en Hoard One Free (2 GB y 3 dispositivos sin tarjeta) o conecta [tu propio servidor](/guides/self-host-hoard), abre la **Biblioteca** y añade esa carpeta una sola vez como juego personalizado.
3. **Juega con historial automático de versiones.** Cada vez que el juego guarda y de nuevo al salir, Hoard crea una copia deduplicada y verificada con SHA-256. Si un crash corrompe la partida, vuelves a la versión anterior con un clic o la sincronizas automáticamente con otro PC o una Steam Deck.

¿Prefieres que Hoard copie solo al cerrar el juego, como mucho cada 10 minutos o solo cuando tú se lo pidas? [Elige cuándo copia Hoard](/guides/back-up-game-saves#elige-cuando-copia-hoard).

Para otros launchers e instalaciones independientes, consulta [sincronizar partidas de juegos fuera de Steam](/guides/non-steam-game-saves).

## La nube de Rockstar en PC

En GTA V y Red Dead Redemption 2 para PC, la nube funciona a través del Rockstar Games Launcher en lugar de Steam Cloud, incluso si compraste el juego en Steam. Igual que Steam Cloud, solo conserva el estado más reciente y no guarda historial: si se sube una partida corrupta, sustituye a la buena. Usar Hoard encima añade historial completo para volver atrás cuando haga falta.

## ¿Mientras tanto juegas a GTA V o Red Dead Redemption 2 en PC?

Los dos están ya en PC y los dos figuran en la base de datos comunitaria de partidas que usa Hoard, así que no hay que indicar ninguna carpeta: Hoard encuentra solo la carpeta `Profiles`. El launcher de Rockstar solo guarda la última copia, así que es el historial lo que te devuelve a la partida de ayer después de un cuelgue o un mod que sale mal. Se configura igual que cualquier otro juego: mira [cómo hacer copia de seguridad de tus partidas](/guides/back-up-game-saves) y [cómo sincronizarlas entre varios PC](/guides/sync-game-saves-across-pcs).

## ¿Puedo respaldar partidas de consola con Hoard?

No en PS5 ni en Xbox. Hoard funciona con archivos locales en Windows, macOS, Linux y Steam Deck; las partidas de consola no salen del sistema cerrado de la consola.

<!-- faq -->

## Preguntas frecuentes

### ¿Está GTA 6 en PC?

Todavía no de forma oficial. GTA 6 salió primero en PS5 y Xbox Series X|S, y Rockstar aún no ha anunciado fecha oficial para PC.

### ¿Dónde están las partidas de GTA 6 en PS5 y Xbox?

En PS5 viven en la consola y en la nube de PlayStation Plus si tienes las subidas automáticas activadas. En Xbox Series X|S se guardan en la consola y se sincronizan gratis con la nube de Xbox.

### ¿Puede Hoard hacer copia de GTA 6 en PC si el juego no está en la base de datos o no usa launcher?

Sí. Hoard vigila cualquier carpeta local en disco sin depender de Steam ni del Rockstar Launcher. Añades la carpeta de guardado una vez como juego personalizado y hace copias automáticas con historial en cada guardado, rollback en un clic si un fallo corrompe el archivo y sincronización entre PC y Steam Deck.

### ¿Qué pasa si el juego sobrescribe un único autoguardado o se corrompe tras un fallo?

Hoard guarda cada escritura como una versión separada y deduplicada en el historial, aunque el juego solo tenga una ranura de autoguardado. Si un cierre inesperado daña la partida, restauras una versión anterior sin perder tu progreso.

### ¿La carpeta de guardado incluye el progreso online?

En los títulos de Rockstar en PC (GTA Online y Red Dead Online), el progreso online se almacena en los servidores de Rockstar y no en archivos locales, así que las copias locales cubren solo el modo historia.
