---
title: "Cómo hacer copias de seguridad de tus partidas automáticamente"
description: "Copia tus partidas de PC automáticamente cada vez que el juego guarda y sincronízalas con tus otros PC y tu Steam Deck, con historial de versiones."
order: 1
updated: 2026-12-28
---

Perder una partida guardada significa perder horas de progreso. **Hoard** es una herramienta gratis y de código abierto (AGPL-3.0) que hace copias de tus partidas de PC automáticamente cada vez que el juego guarda, verifica cada fichero con SHA-256, conserva un historial completo de versiones para volver atrás en un clic y sincroniza tus partidas entre PCs y Steam Deck.

## Qué guarda Hoard (y por qué el backup automático supera al manual)

Las herramientas de copia local manual solo te salvan si te acuerdas de ejecutarlas antes de un cuelgue o un mod roto, y una copia en el mismo disco desaparece si ese disco falla. Hoard resuelve ambos problemas de forma automática, incluso en un solo PC: su servicio en segundo plano detecta las carpetas de guardado de tus juegos y versiona cada partida fuera del equipo, ya sea en **Hoard One** (nuestra nube gestionada opcional en la UE, recomendada para todos y **gratis para siempre** con 2 GB, 3 dispositivos e historial completo sin tarjeta) o en tu propio servidor autoalojado sin cuotas.

Aunque 2 GB puedan parecer poco a primera vista, la mayoría de partidas ocupan entre kilobytes y unos pocos megas, y Hoard deduplica cada versión por hash de contenido (los ficheros que no cambian se guardan una sola vez en todo el historial, reduciendo el espacio **entre 10x y 100x** frente a copias completas, mientras la compresión zstd aligera transferencias y discos autoalojados). Casi todo el mundo funciona en el plan gratuito de 2 GB sin tocar nunca el límite.

Para saber dónde guarda cada juego sus partidas, Hoard lee el manifiesto comunitario de PCGamingWiki (más de 20.000 juegos) y suma 10 señales de detección: launchers de Steam, Epic, GOG y Xbox, prefijos de Proton y Wine, procesos en ejecución, barrido de disco, registro de Windows y presets para 21 emuladores.

## Configura las copias automáticas

1. **Descarga e instala Hoard** para Windows, macOS o Linux desde la página de descargas.
2. Inicia sesión o apunta la app a tu servidor autoalojado.
3. Abre la **Colección**. Hoard busca los juegos instalados y lista las partidas que encuentra.
4. Añade los juegos que quieras proteger. Hoard localiza cada carpeta de guardado automáticamente; puedes añadir una ruta a mano si un juego no se detecta.
5. Deja activado el **modo automático**. Hoard vigila las carpetas de guardado y hace una copia cada vez que el juego guarda.

A partir de ahí cada sesión queda guardada sin que hagas nada.

## Dónde guardan realmente sus partidas los juegos de PC

No hay un único sitio, y ése es justo el motivo de que exista una herramienta así. En la práctica, una partida acaba en alguno de estos lugares:

- **Dentro de Steam**, en `userdata/<UserID>/<AppID>/remote/`, la carpeta que sincroniza el propio Steam Cloud.
- **`Documentos\My Games\…`**, lo más parecido a una convención que tiene Windows.
- **`%APPDATA%`, `%LOCALAPPDATA%` o `LocalLow`**, donde escriben la mayoría de juegos de Unity y Unreal.
- **`%USERPROFILE%\Saved Games`**, que usa un grupo más pequeño pero tozudo de títulos.
- **La propia carpeta de instalación del juego**, donde todavía guardan sorprendentes cantidades de títulos antiguos.
- **En Linux**, `~/.local/share` o `~/.config` para los juegos nativos, y dentro del prefijo de Proton — `steamapps/compatdata/<AppID>/pfx/drive_c/users/steamuser/…` — para los de Windows.
- **En macOS**, `~/Library/Application Support`.

De dónde venga el juego importa poco: los de GOG, Epic e itch caen en el mismo puñado de sitios, porque lo deciden el motor y el desarrollador, no la tienda.

Para algunos juegos populares hay una página con las rutas exactas, qué hay en la carpeta y las trampas que evitar: [Cyberpunk 2077](/guides/cyberpunk-2077-save-location), [Crimson Desert](/guides/crimson-desert-save-location), [Marvel's Spider-Man 2](/guides/spider-man-2-save-location), [Baldur's Gate 3](/guides/baldurs-gate-3-save-location) [Palworld](/guides/palworld-save-location), [Elden Ring](/guides/elden-ring-save-location) y [GTA 6](/guides/gta-6-save-location), o consulta [más de 300 rutas de partidas](/saves).

## Qué se copia y qué no

Una carpeta de partidas rara vez contiene sólo partidas, así que Hoard reparte lo que encuentra en tres montones:

- **Los datos de partida** se copian y se restauran. Eso es tu progreso.
- **Los ficheros que son de una máquina concreta** — configuración, registros y similares — se suben para que formen parte de la copia, pero nunca se escriben encima de la copia de otro PC. Tus ajustes gráficos siguen siendo tuyos.
- **La basura** — cachés, volcados de fallos, temporales — se ignora, para que una copia no se hinche con cosas que nunca querrías de vuelta.

## Cuándo se hace la copia

Hoard vigila la carpeta y la captura **cada vez que el juego guarda**, también a mitad de partida, y otra vez al salir. Nunca copia un fichero a medias: espera a que la carpeta lleve unos segundos quieta y, si el juego aún tiene un fichero abierto, espera también a que lo suelte. Los juegos que guardan sin parar tienen un intervalo mínimo entre copias, para que una tarde de juego no se convierta en cien versiones.

Lo que llega de tus otras máquinas va al revés: espera a que cierres el juego, así que tu partida nunca cambia mientras juegas.

Cada captura es una versión. Las instantáneas se guardan por hash de contenido, así que un fichero que no cambia se almacena una sola vez: diez versiones de una partida de 2 GB en la que cambia poco entre sesiones ocupan unos 2 GB, no 20.

### Elige cuándo copia Hoard

Copiar en cada guardado es lo que viene de fábrica, no una norma. Decides tú:

- **Cada vez que el juego guarda:** lo que viene de fábrica. La copia sube 5 segundos después de la última escritura, y con **Esperar antes de copiar**, en **Ajustes**, eliges entre 3 y 15. Si el juego no para de escribir, sube a los 30 segundos. Un juego que autoguarda sin parar se queda en una versión por minuto.
- **Solo al cerrar el juego:** **Hacer la copia al cerrar el juego**, en **Ajustes**, lo activa para todos los juegos, y cada juego puede elegir lo suyo. Las sesiones muy largas siguen teniendo una copia cada cuatro horas por seguridad, y si Hoard no ve que el juego está abierto, copia según guarda.
- **Cada cierto tiempo:** en la página del juego, el preajuste **Ahorro de datos** hace como mucho una copia cada 10 minutos, y **Sesión corta**, como mucho una cada 30 segundos.
- **Solo cuando tú quieras:** con **Todo manual**, en **Ajustes**, nada sube ni baja por su cuenta. Pulsas **Copiar ahora**, un botón que funciona en todos los modos.
- **Con tu propio horario:** `hoard backup <save-id>` copia un juego desde la terminal, así que cron o el Programador de tareas de Windows pueden lanzarlo cada cuanto quieras. `hoard saves` te da los identificadores.

## Y sincronizadas en todas tus máquinas

Una copia ya te salva de un fichero corrupto. Si juegas en más de una máquina, esas mismas copias te dan también la sincronización: instala Hoard en tus otros PC o en una Steam Deck con la misma cuenta y Hoard empareja cada juego entre ellos. Cuando dejas de jugar en uno, la partida más reciente te espera en el siguiente. Más en [sincronizar partidas entre varios PC](/guides/sync-game-saves-across-pcs) y [entre Steam Deck y PC](/guides/sync-saves-steam-deck-pc).

## Copias sin pasar por nuestros servidores

Si prefieres no usar la nube de nadie, levanta `hoard-server` tú mismo y apunta la aplicación ahí. Tus partidas van de tu PC a tu disco: sin cuenta con nosotros, sin telemetría hacia nosotros y sin nada que pase por nuestros servidores. Mira [cómo autoalojar Hoard](/guides/self-host-hoard).

## Consejo: revisa tu historial

Abre la pestaña **Versiones** de un juego para ver cada copia con su fecha y tamaño. Desde ahí puedes restaurar cualquier versión anterior con un clic. Tus partidas viajan cifradas, se almacenan en la UE y puedes exportarlas o borrarlas cuando quieras.

¿Quieres ver cómo se compara Hoard con las herramientas de copia manual? Lee nuestra [comparativa completa de backup y sync de partidas](/guides/game-save-sync-comparison) o el cara a cara [Hoard frente a Ludusavi](/guides/ludusavi-alternative).

<!-- faq -->

## Preguntas frecuentes

### ¿Hoard es gratis para hacer backup de partidas? ¿Bastan los 2 GB?

Sí. La app de escritorio, la CLI, el plugin de Decky y el servidor son 100 % gratis y de código abierto (AGPL-3.0). El backup gestionado en la nube (**Hoard One**) es opcional, recomendado para no tener que montar nada, e incluye **2 GB, 3 dispositivos e historial completo gratis** (sin tarjeta), algo que ninguna otra herramienta open source de partidas ofrece lista para usar. Como las partidas suelen pesar muy poco y Hoard deduplica los ficheros sin cambios entre versiones (ahorrando **entre 10x y 100x** a lo largo del historial frente a copias completas, con compresión zstd en transferencias y en servidores propios), la mayoría de jugadores nunca llena los 2 GB. Pro (1,99 €/mes, 100 GB, dispositivos ilimitados) es puramente opcional, y autoalojarlo no tiene límites.

### ¿Hoard hace copias mientras juego?

Sí. Cada vez que el juego termina de escribir una partida y la carpeta se queda quieta unos segundos, Hoard la copia, y otra vez al salir. Nunca sube un fichero a medio escribir, y lo que llega de tus otras máquinas espera a que cierres el juego. ¿Prefieres que Hoard copie solo al cerrar el juego, como mucho cada 10 minutos o solo cuando tú se lo pidas? [Elige cuándo copia Hoard](/guides/back-up-game-saves#elige-cuando-copia-hoard).

### ¿Cuánto espacio necesitan mis partidas?

Menos del que imaginas. Las versiones se deduplican por hash de contenido, así que sólo ocupa espacio nuevo lo que cambió de verdad entre sesiones: la mayoría de colecciones caben de sobra en un par de gigas.

### ¿Y si uno de mis juegos no se detecta?

Apunta Hoard a la carpeta a mano y la rastreará como cualquier otra. La detección cubre miles de títulos, pero un juego que guarde en un sitio raro, o que hayas instalado a mano, a veces necesita la pista.

### ¿Copia también mis mods?

Hoard rastrea la carpeta de partidas, así que los mods que vivan en otro sitio no entran en la copia. Es deliberado: los mods son grandes, se vuelven a descargar, y una carpeta de mods sincronizándose entre máquinas da más problemas de los que resuelve.

### ¿Cambia algo si me autoalojo?

Apenas. La misma detección, la misma captura automática. La única diferencia es un ajuste por defecto: un servidor autoalojado va podando las versiones antiguas con el tiempo, y puedes desactivarlo en su configuración.
