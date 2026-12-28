---
title: "Partidas de juegos fuera de Steam: Heroic, Lutris y Deck"
description: "Dónde guardan los juegos fuera de Steam, Heroic, Lutris, DRM-free y carpetas personalizadas en PC y Steam Deck, y cómo sincronizarlos con Hoard."
order: 11.5
updated: 2026-12-28
---

Steam Cloud solo funciona en juegos comprados en Steam donde el desarrollador lo activó. Todo lo demás —instaladores offline de GOG, juegos de itch.io, títulos lanzados con Heroic, Lutris o Bottles, accesos directos fuera de Steam en Steam Deck e instalaciones independientes o personalizadas en PC— queda sin nube. [Hoard](/download) vigila carpetas locales directamente en disco, detecta miles de juegos fuera de Steam de forma automática y permite añadir cualquier carpeta personalizada con un clic y con historial completo de versiones.

## Dónde guardan sus partidas los juegos fuera de Steam

La mayoría usa exactamente los mismos sitios que en Windows, pero dentro de un prefijo Wine o Proton cuando corren en Linux o Steam Deck:

| Entorno | Ruta habitual de guardado |
|---|---|
| **Windows (DRM-free, itch.io, independientes)** | `Documents\My Games`, `%USERPROFILE%\Saved Games`, `%APPDATA%`, `%LOCALAPPDATA%`, `AppData\LocalLow` o la carpeta de instalación |
| **Steam Deck (añadido como juego que no es de Steam)** | `~/.local/share/Steam/steamapps/compatdata/<ID de 10 dígitos>/pfx/drive_c/users/steamuser/...` |
| **Heroic (Epic, GOG, Amazon en Linux/Deck)** | `~/Games/Heroic/Prefixes/default/<Juego>/pfx/drive_c/users/steamuser/...` (o `drive_c/users/<usuario>/`) |
| **Lutris** | `~/Games/<juego>/drive_c/users/<usuario>/...` |
| **Bottles** | `~/.var/app/com.usebottles.bottles/data/bottles/bottles/<botella>/drive_c/users/<usuario>/...` |

Dos trampas muy comunes en Steam Deck:

- **IDs aleatorios para juegos fuera de Steam.** Los juegos de Steam usan su AppID en `compatdata/`, pero un acceso directo no-Steam genera un número largo de 10 dígitos. Si quitas ese acceso directo de Steam, puede borrar el prefijo entero —y todas tus partidas dentro— si no hiciste copia antes.
- **Instalaciones independientes o no listadas.** Juegos recién salidos, mods o copias sin launcher siguen guardando archivos normales en disco.

## Cómo encontrar la carpeta de cualquier juego en 60 segundos

Si un juego fuera de Steam aún no figura en la base de datos comunitaria:

1. Abre el juego, guarda partida y sal.
2. **Windows:** abre el Explorador en `C:\Users\<tu usuario>`, escribe `datemodified:today` en la búsqueda y ordena por fecha de modificación. Revisa también la carpeta de instalación del juego.
3. **Linux / Steam Deck:** ejecuta `find ~ -type f -mmin -5 -not -path '*/.cache/*'` en la terminal para ver el archivo exacto que acaba de cambiar.

Cuando veas la carpeta, solo tienes que señalársela una vez a Hoard. Ver [dónde se guardan las partidas en PC](/guides/where-are-pc-game-saves-stored) para el mapa completo.

## Respaldar y sincronizar juegos fuera de Steam con Hoard

Hoard trabaja por carpeta en disco, no por tienda, así que una copia DRM-free en tu PC y una instalación en Heroic o Proton en tu Steam Deck comparten un único historial:

1. [Instala Hoard](/download) en tu PC y Steam Deck e inicia sesión en **Hoard One Free** (2 GB y 3 dispositivos sin tarjeta) o conecta [tu propio servidor](/guides/self-host-hoard).
2. Abre la **Colección**. Hoard escanea automáticamente la base de datos comunitaria (más de 20.000 juegos) y los prefijos de Heroic, Lutris, Bottles y Proton, además de accesos directos no-Steam añadidos a Steam.
3. Para cualquier juego independiente, personalizado o no listado, **añade su carpeta de guardado a mano** una sola vez.
4. Juega con normalidad. Hoard crea snapshots en cada guardado y al salir, verifica cada archivo con SHA-256, deduplica versiones y nunca sobrescribe una partida mientras el juego sigue abierto.

¿Prefieres que Hoard copie solo al cerrar el juego, como mucho cada 10 minutos o solo cuando tú se lo pidas? [Elige cuándo copia Hoard](/guides/back-up-game-saves#elige-cuando-copia-hoard).

En Steam Deck, `hoardd` corre en silencio en modo Juego y [el plugin de Decky de Hoard](/download#decky) te deja copiar, restaurar cualquier versión, pausar y buscar juegos nuevos desde ahí, y te avisa cuando una partida sube, baja o falla.

## Hoard One o tu propio servidor

Hoard es gratis y de código abierto (AGPL-3.0). **Hoard One** está alojado en la UE y es gratis con 2 GB y 3 dispositivos. Si prefieres mantenerlo en casa, ejecuta `hoard-server` en tu PC, NAS o Raspberry Pi: sin cuenta con nosotros, sin telemetría hacia nosotros y sin cuotas nuestras. Ver [cómo autoalojar Hoard](/guides/self-host-hoard).

<!-- faq -->

## Preguntas frecuentes

### ¿Funciona Steam Cloud con juegos que no son de Steam añadidos a la biblioteca?

No. Añadir un ejecutable externo a Steam solo crea un acceso directo y un prefijo Proton; Steam nunca sube esas partidas a Steam Cloud.

### ¿Qué pasa con las partidas si borro un juego fuera de Steam en la Steam Deck?

Steam puede eliminar su carpeta `compatdata/<ID de 10 dígitos>` junto con todas las partidas guardadas dentro. Tener esa carpeta respaldada en Hoard conserva todas tus versiones a salvo.

### ¿Puede Hoard sincronizar un juego que no está en ninguna base de datos?

Sí. Hoard vigila cualquier carpeta local en disco sin depender de ningún launcher. Añádela una vez como juego personalizado y tendrás snapshots automáticos, rollback ante fallos y sincronización entre equipos.

### ¿Puedo sincronizar partidas entre Windows y Heroic o Lutris en Steam Deck?

Sí. Hoard une la carpeta de Windows de tu sobremesa con la carpeta equivalente dentro del prefijo Proton o Wine de tu Steam Deck en un mismo historial.

### ¿Cómo sabe Hoard que un juego con Proton o Wine sigue abierto?

Por el `.exe` del propio juego. Con Proton y Wine el sistema muestra cualquier juego de Windows como Wine, así que Hoard busca el ejecutable del juego entre los ficheros que Wine ha cargado y lo reconoce como a cualquier otro juego. Así una partida que llega de otra máquina espera a que salgas, y Hoard hace otra copia en cuanto sales.

### ¿Hoard pisa los ajustes gráficos entre PC y Steam Deck?

Por defecto Hoard copia los archivos de ajustes junto con la partida pero no aplica los de otra máquina al restaurar, así que la Steam Deck mantiene su resolución y controles.
