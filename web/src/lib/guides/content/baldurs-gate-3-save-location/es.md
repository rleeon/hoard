---
title: "Dónde están las partidas de Baldur's Gate 3 (PC y Steam Deck)"
description: "Dónde guarda Baldur's Gate 3 sus partidas en Windows, Steam Deck y Mac, qué es partida y qué son mods o ajustes, el modo Honor, copia y sincronización."
order: 23
updated: 2026-12-23
---

En Windows, Baldur's Gate 3 guarda sus partidas en `%LOCALAPPDATA%\Larian Studios\Baldur's Gate 3\PlayerProfiles\Public\Savegames\Story`, una carpeta por partida. Es la ruta que da Larian en su propio FAQ de soporte. Debajo tienes las rutas de Steam Deck y Mac, lo que hay junto a las partidas, el modo Honor y cómo tenerlo todo copiado y sincronizado entre tu PC y tu Steam Deck.

## Dónde guarda Baldur's Gate 3 las partidas

- **Windows:** `%LOCALAPPDATA%\Larian Studios\Baldur's Gate 3\PlayerProfiles\Public\Savegames\Story`
- **Steam Deck** (versión nativa, la predeterminada desde septiembre de 2025): `~/.local/share/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`
- **Steam Deck con Proton, y otros PC con Linux:** `~/.local/share/Steam/steamapps/compatdata/1086940/pfx/drive_c/users/steamuser/AppData/Local/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`
- **Mac:** `~/Documents/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`

Desde el Hotfix 34, en septiembre de 2025, la Steam Deck ejecuta una versión nativa del juego que guarda fuera de Proton, en la primera carpeta de arriba. Larian solo da soporte a esa versión en la Steam Deck: los demás PC con Linux siguen ejecutando la versión de Windows con Proton, con las partidas dentro del prefijo de Proton que Steam mantiene para él; `1086940` es el ID del juego en Steam. Las partidas de antes del cambio se quedan en ese prefijo. Con Steam Cloud activado, las más recientes llegan solas a la carpeta nueva; sin él, copia la carpeta `Savegames` una vez desde el modo escritorio. Si el juego está en la microSD, la carpeta `compatdata` de ese prefijo está en la tarjeta.

## Qué es partida y qué no

Cada partida es **una carpeta** dentro de `Story`, con un fichero `.lsv` y una miniatura. Lo que hay alrededor es otra cosa:

- **`Mods`** (dentro de `Baldur's Gate 3`) guarda los ficheros de los mods.
- **`modsettings.lsx`** (dentro de `PlayerProfiles\Public`) es la lista de mods activos y su orden de carga.
- **Los ajustes**, como gráficos y controles, son ficheros de configuración junto al perfil, no parte de una partida.

El que pilla a la gente son los mods. Una partida hecha con mods espera que esos mismos mods estén activos al cargarla. Si llevas una partida con mods a otro PC, llévate también la lista de mods, o el juego avisará de que faltan y puede que la partida no cargue como esperas.

## Cuánto ocupan las partidas de Baldur's Gate 3

Una partida suelta ocupa poco. El problema es que cada partida que guardas, sea manual, rápida o automática, es otra carpeta dentro de `Story`, y en una campaña larga se acumulan. Es habitual que la carpeta `Story` pase de 1 GB, y algunas llegan a varios.

Para adelgazarla, borra desde la pantalla de carga del juego las partidas que ya no vas a usar, o borra sus carpetas de `Story` con el juego cerrado. Conserva las más recientes y alguna a la que quieras poder volver antes de una decisión importante.

## El modo Honor

El modo Honor mantiene una única partida que el juego sobrescribe mientras juegas, y si tu grupo cae, la partida de Honor se acaba (puedes seguir en modo Personalizado, sin el Honor). Copiar esa partida es decisión tuya: una copia de antes de un combate difícil es, técnicamente, una vuelta atrás, y hay jugadores que la quieren justo para un cuelgue o un fallo del juego, mientras otros lo ven como hacer trampa al modo. Una herramienta de copias guarda las versiones igual; si alguna vez restauras una, es cosa tuya y de los dados.

## ¿Baldur's Gate 3 tiene partidas en la nube?

Sí. En Steam usa Steam Cloud, que mantiene al día las últimas partidas entre máquinas con la misma cuenta. Sólo guarda el estado actual: si una partida se corrompe o la actualización de un mod la rompe, ésa es la versión que se sincroniza.

## Cópiala a mano

1. Cierra el juego del todo.
2. Copia la carpeta `PlayerProfiles` entera desde la ruta de arriba (contiene `Savegames` y `modsettings.lsx`).
3. Para restaurar, cierra el juego y vuelve a copiarla.

## Copia y sincronización automáticas con Hoard

[Hoard](/download) copia la carpeta de partidas cada vez que el juego guarda y otra vez al salir, y guarda todas las versiones, así que una partida rota por la actualización de un mod o por un parche está a una restauración. También mantiene la carpeta sincronizada entre tus PC y una Steam Deck. ¿Prefieres que Hoard copie solo al cerrar el juego, como mucho cada 10 minutos o solo cuando tú se lo pidas? [Elige cuándo copia Hoard](/guides/back-up-game-saves#elige-cuando-copia-hoard).

1. Instala Hoard e inicia sesión en Hoard One, recomendado para todos, o apúntalo a [tu propio servidor](/guides/self-host-hoard).
2. Abre la **Biblioteca**. Baldur's Gate 3 se detecta a partir de tu biblioteca de Steam y de la base de datos comunitaria de partidas.
3. Juega. La primera versión aparece en el historial poco después de que el juego guarde.

Cada copia añade una versión con todas las partidas dentro. Para volver atrás, abre el historial y [restaura una versión anterior](/guides/restore-a-game-save); lo que tienes ahora en el PC se copia antes, así que probar una vieja nunca es un viaje sin vuelta.

### Carpetas de partidas grandes

Hoard trata la carpeta `Story` entera como una sola partida, así que el tamaño que cuenta es el de la carpeta. Pero cada partida de dentro es un fichero aparte, y una copia solo sube los ficheros nuevos o cambiados: las partidas que ya están guardadas no se vuelven a enviar ni a guardar, así que diez versiones de la carpeta ocupan poco más que una, no diez veces más.

En el plan gratuito de Hoard One una partida puede ocupar hasta 1 GB, y puedes subirlo a 1,5 GB en la app, en **Cuenta**, **Tamaño por partida**. [Pro](/pricing) lo lleva a 10 GB por partida y 100 GB en total. En tu propio servidor el límite lo pones tú: `max_snapshot_size_mb` en su configuración, 4 GB en el fichero de ejemplo. Si la carpeta pasa del límite, Hoard te avisa y espera a que la carpeta cambie; en tu PC no se toca nada.

<!-- faq -->

## Preguntas frecuentes

### ¿Dónde están las partidas de Baldur's Gate 3 en Steam Deck?

Con la versión nativa, la predeterminada desde septiembre de 2025: `~/.local/share/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`. Si forzaste Proton en las propiedades del juego, están dentro de su prefijo: `~/.local/share/Steam/steamapps/compatdata/1086940/pfx/drive_c/users/steamuser/AppData/Local/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`.

### ¿Puedo pasar una partida con mods a otro PC?

Sí, siempre que el otro PC tenga los mismos mods instalados y activos en el mismo orden. Copia `modsettings.lsx` junto con la partida e instala los mismos ficheros de mods.

### ¿Puedo hacer copia de una partida del modo Honor?

La partida es una carpeta normal, así que sí, cualquier herramienta de copias puede copiarla. Si restaurarla encaja con el espíritu del modo, lo decides tú.

### ¿Por qué no se copia mi partida de Baldur's Gate 3?

Casi siempre porque la carpeta `Story` ha pasado del límite por partida, 1 GB en el plan gratuito de Hoard One. Borra las partidas que ya no necesites desde la pantalla de carga del juego, o sube el límite a 1,5 GB en **Cuenta**, **Tamaño por partida**.

### ¿Por qué mi partida dice que faltan mods?

Se hizo con mods que ahora no están activos. Vuelve a activar los mismos mods, en el mismo orden, y cargará con normalidad.
