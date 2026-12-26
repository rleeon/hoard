---
title: "Comparativa de sync de partidas: Hoard, Ludusavi, Syncthing"
description: "Hoard, Ludusavi, Syncthing, OpenSave, GameSave Manager, SaveState, EmuSync y más, comparados: copias automáticas y sync de partidas lado a lado."
order: 4
updated: 2026-12-23
---

Steam Cloud solo cubre los juegos que compraste en Steam, y solo cuando el desarrollador activó la función. Emuladores, GOG, Epic, itch.io, juegos sin DRM o con mods quedan fuera, e incluso cuando Steam Cloud funciona solo guarda la última copia sin historial de versiones. Por otro lado, una copia local manual solo te salva si te acuerdas de lanzarla antes de un cuelgue o un mod roto, y si vive en el mismo disco desaparece el día que falla ese disco.

Si buscas una sola herramienta que resuelva **el backup automático de partidas guardadas y la sincronización entre dispositivos** desde el primer minuto, **Hoard es la opción más completa**: gratis y de código abierto (AGPL-3.0), captura automática cada vez que el juego guarda, verificación SHA-256, historial completo de versiones tanto en un solo PC como entre varios equipos, y una nube gestionada en la UE opcional (**Hoard One**, gratis con 2 GB y 3 dispositivos sin tarjeta, algo que ninguna otra herramienta open source de partidas ofrece lista para usar) o autoalojamiento sin límites en tu propio equipo. **Ludusavi** queda en segundo lugar si buscas estrictamente copias locales manuales sin ningún servicio ni servidor en segundo plano. Aquí tienes cómo se comparan Hoard, Ludusavi y el resto de herramientas, con una tabla completa que puedes comprobar punto por punto.

## 1. Hoard (la mejor opción general para backup automático y sync)

Hoard hace copia de cada partida automáticamente en cuanto el juego termina de escribirla, tanto si juegas en un solo PC como entre un sobremesa, un portátil y una Steam Deck. El motor corre como un servicio ligero en segundo plano, `hoardd`, sin ventana abierta, así que funciona en el modo Juego de SteamOS igual que en Windows, Linux y macOS. Espera a que la carpeta lleve unos segundos quieta para no capturar nunca un fichero a medio escribir, hace una copia extra al cerrar el juego y nunca sustituye la partida de un juego abierto (lo que llega de otra máquina espera a que salgas). ¿Prefieres que Hoard copie solo al cerrar el juego, como mucho cada 10 minutos o solo cuando tú se lo pidas? [Elige cuándo copia Hoard](/guides/back-up-game-saves#elige-cuando-copia-hoard).

- **100 % gratis y open source, con backup en la nube opcional que nadie más regala.** La app de escritorio, la CLI, el plugin de Decky Loader y el servidor son gratis bajo AGPL-3.0. **Hoard One**, nuestra nube gestionada en la UE recomendada para todo el mundo, es completamente opcional y empieza **gratis para siempre** con 2 GB, 3 dispositivos, juegos ilimitados e historial completo (sin tarjeta). Aunque 2 GB puedan parecer poco sobre el papel, la mayoría de partidas ocupan entre kilobytes y unos pocos megas, y Hoard deduplica cada versión por hash de contenido (los ficheros que no cambian se guardan una sola vez en todo tu historial, reduciendo el espacio **entre 10x y 100x** frente a copias completas de carpeta, mientras la compresión zstd hace las transferencias rápidas y aligera el almacenamiento autoalojado). La mayoría de jugadores funciona sin tocar nunca ese límite de 2 GB. El plan Pro (1,99 €/mes por 100 GB y dispositivos ilimitados) es opcional para bibliotecas enormes, o puedes ejecutar `hoard-server` en tu PC, NAS o Raspberry Pi **sin cuotas, sin cuenta con nosotros y sin telemetría hacia nosotros**.
- **Sirve tanto para backup en un solo PC como para sincronizar varios equipos.** Incluso con un único ordenador, Hoard te da copias automáticas sin acordarte de nada y una copia fuera del equipo (regla 3-2-1) para que una partida corrupta, un mod fallido o un SSD roto no borren tu progreso. Si añades otro PC o una Steam Deck, ese mismo historial se sincroniza solo, incluso con la otra máquina apagada.
- **Todas las versiones guardadas y verificadas con SHA-256.** Cada guardado es una versión a la que puedes volver en un clic desde la app o con `hoard restore`, también tras un fallo de disco o una instalación limpia. Cada fichero se verifica con SHA-256 al subir y al restaurar, y Hoard guarda antes una copia de lo que reemplaza para que hasta la restauración sea reversible.
- **La detección automática más amplia:** más de 20.000 juegos del manifiesto comunitario de PCGamingWiki más 10 señales de detección (launchers de Steam, Epic, GOG y Xbox, prefijos de Proton y Wine, procesos en ejecución, barrido de disco, registro de Windows, presets para 21 emuladores de PCSX2, Dolphin y RPCS3 a Ryujinx, Cemu, DuckStation y RetroArch, y carpetas personalizadas para cualquier título no listado).
- **Windows, Linux, macOS y SteamOS**, con la misma app de escritorio en los cuatro, CLI sin interfaz para servidores y su propio [plugin de Decky Loader](/download#decky) para gestionar copias, restauraciones y estado desde el modo Juego.

**Mejor si:** quieres la solución más completa para olvidarte del problema, con backup automático de partidas, historial de versiones y sincronización entre equipos, gratis en la nube gestionada en la UE o autoalojada.

## 2. Ludusavi

Ludusavi (de mtkennerly) es una conocida herramienta gratuita y open source (MIT) con interfaz y CLI para Windows, macOS y Linux. Lee el manifiesto comunitario de ubicaciones de partidas de PCGamingWiki, guarda copias locales versionadas en tu disco y puede subir copias a tu propia nube si configuras Rclone.

**Mejor si:** quieres estrictamente copias locales manuales bajo demanda en tu propio disco sin ningún servicio en segundo plano ni servidor en ningún sitio, o ya mantienes tu propio montaje con Rclone y Playnite.

**Dónde se queda:** por defecto, **Ludusavi es manual y solo local**. No vigila tus juegos ni hace copia automática cuando guardas; si no configuras por tu cuenta tareas programadas, scripts o un complemento de Playnite, olvidarte de lanzarlo antes de un cuelgue o una corrupción te deja sin copia reciente. De serie, además, las copias viven en la misma máquina (sin protección fuera del equipo si falla el disco), y la sincronización entre ordenadores tienes que montarla a mano: configurar un remoto de Rclone, subir copias y acordarte de restaurar en el otro PC *antes* de jugar.

## Tabla comparativa lado a lado

| Herramienta | Backup automático al guardar | Sincronización automática | Funciona con el otro equipo apagado | Dónde viven las partidas | Historial de versiones | Plataformas | Precio y licencia |
|---|---|---|---|---|---|---|---|
| **Hoard** | Sí: cada guardado, al cerrar, cada cierto tiempo o a mano | Sí, automática | Sí | Nube EU gratis opcional (Hoard One, 2 GB) o tu propio servidor (disco / S3) | Todas las versiones, deduplicadas por hash (10x-100x menos espacio) | Win · Linux · macOS · Deck | Gratis (AGPL-3.0); nube Pro opcional 1,99 €/mes; self-host sin límites |
| **Ludusavi** | No (manual, o scripts / Playnite aparte) | No (manual, o Rclone aparte) | Solo con remoto de Rclone propio | Disco local, más tu remoto de Rclone | Copias locales versionadas | Win · Linux · macOS · Deck | Gratis (MIT) |
| **Syncthing** | Espejo continuo (no entiende partidas) | Sí, espejo en vivo | No, los dos tienen que estar encendidos | Solo en tus dispositivos | Versionado por fichero suelto | Todas | Gratis (MPL-2.0) |
| **OpenSave** | Sí, instantáneas | Sí, punto a punto | No, salvo que configures espejo en nube | Tus dispositivos, espejo en nube opcional | Instantáneas y ramas | Win · Linux · macOS · Deck | Gratis (MIT) |
| **OpenCloudSaves** | A través de tu nube | A través de tu nube | Sí, a través de la nube | OneDrive / Drive / Dropbox / Nextcloud | Lo que guarde la nube | Win · Linux · macOS | Código abierto, archivado (2025) |
| **Game Backup Monitor** | Al cerrar el juego | No | No sincroniza | Archivos 7-Zip locales | Copias locales numeradas | Windows · Linux | Gratis (GPL-3.0) |
| **GameSave Manager** | Manual o programado | A través de tu nube (Sync & Link) | Sí, a través de la nube | Local, más Dropbox / OneDrive | Lo que guarde la nube | Windows | Gratis, código cerrado |
| **Game Save Manager (GSM)** | Manual | No (exportar / importar) | No sincroniza | Copias locales | Copias locales rotativas | Windows | Gratis (GPL-3.0) |
| **SaveState** | Manual / bajo demanda | Subida opcional de archivos | Sí, a través de tu almacenamiento | Zips locales, más Drive / WebDAV / FTP / SMB / Git | Archivos rotativos | Windows · Linux · Android | Gratis (GPL-3.0) |
| **EmuSync** | Automático o bajo demanda | Sí, a través de tu nube | Sí, a través de la nube | Drive / Dropbox / OneDrive o carpeta compartida | Copias locales por dispositivo | Windows · Linux · Deck | Gratis (GPL-3.0) |
| **Aletheia** | Manual por launcher | No | No sincroniza | Tu almacenamiento | Copias locales | Win · Linux · macOS | Gratis (AGPL-3.0) |
| **SaveSync** | Sí (enfoque cooperativo) | Sí, incluso con amigos | Sí, a través de Steam | Entradas privadas de Steam Workshop | Según la app | Windows | De pago, código cerrado |
| **Tachyon** | Sí | Sí, por su propia nube | Sí | Solo la nube de Tachyon | Versiones y líneas temporales | Windows (beta) | Beta cerrada, sin self-host |

## Syncthing

No es una herramienta de juegos: es un espejo de carpetas peer-to-peer de propósito general, y muy bueno. Le señalas una carpeta de partidas y aparece en tus otros dispositivos.

**Mejor si:** ya lo tienes montado y quieres los ficheros en dos sitios sin nube por medio.

**Dónde se queda:** replica, no fotografía. Una partida corrupta llega a todos los dispositivos en segundos, exactamente igual de rápido que una buena. Su versionado es por fichero, sin noción de qué es una sesión de juego, así que "volver a como estaba el martes por la noche" es algo que reconstruyes a mano. Dos máquinas que jugaron sin conexión te dan ficheros de conflicto, no una fusión.

## OpenSave

Sincronización peer-to-peer hecha específicamente para partidas, en Go, con licencia MIT, para Windows, Linux, Steam Deck y, desde la versión 2.4, macOS. Sin cuenta y sin servidor: los dispositivos se emparejan entre ellos y sincronizan por la red local o a través de un código de sala en un relay. Fotografía cada cambio, tiene ramas para partidas paralelas, resuelve conflictos por linaje de sincronización en vez de por reloj, y transfiere solo los bloques que cambiaron. Opcionalmente puede replicar a Drive, Dropbox, OneDrive o WebDAV.

**Mejor si:** te niegas a usar cualquier servidor o cuenta y tus dispositivos coinciden encendidos lo bastante a menudo.

**Dónde se queda:** peer-to-peer significa que la partida vive solo en tus dispositivos. Si muere la Deck que tenía la única copia reciente y nunca configuraste la réplica, se acabó. Los dos dispositivos tienen que estar en marcha para que haya sincronización.

## OpenCloudSaves

Una interfaz multiplataforma que sincroniza tus carpetas de partidas contra una nube que ya pagas (OneDrive, Google Drive, Dropbox, Nextcloud) usando Rclone por debajo.

**Mejor si:** quieres tus partidas en una cuenta de almacenamiento que ya tienes, con una interfaz en vez de ficheros de configuración de Rclone.

**Dónde se queda:** el proyecto se archivó en enero de 2025 y ya no tiene mantenimiento, así que no recibirá arreglos para juegos nuevos ni para actualizaciones del sistema. Además, no hay deduplicación por contenido. Diez copias de una partida de 2 GB son 20 GB de tu cuota de Drive, y las nubes de disco sincronizan ficheros, no sesiones de juego, así que lo que recuperas es como estuviera la carpeta en ese momento.

## Game Backup Monitor

Primero Windows, y el original de todo este género. GBM vigila el proceso del juego y, cuando sales, comprime la partida con 7-Zip y guarda un historial numerado.

**Mejor si:** estás en un solo PC con Windows y quieres un archivo comprimido local sin pensar en nada.

**Dónde se queda:** es una herramienta de archivo local, no de sincronización ni de copia fuera del equipo. Llevar el archivo a una segunda máquina es cosa tuya, y Steam Deck / SteamOS no es su terreno.

## GameSave Manager

Una herramienta veterana y gratuita para Windows, de código cerrado y con su propia base de datos de juegos. Hace copias y restaura, y su función más conocida, **Sync & Link**, mueve la carpeta de partidas a una carpeta en la nube como Dropbox u OneDrive y deja un enlace en su lugar, para que el cliente de la nube la mantenga sincronizada.

**Lo mejor si:** estás en Windows, ya vives en Dropbox u OneDrive y quieres que la partida simplemente esté ahí.

**Dónde se queda:** solo Windows, y Sync & Link significa que un cliente de nube genérico sincroniza la carpeta viva mientras el juego escribe en ella, el mismo patrón que hace [arriesgado Syncthing para las partidas](/guides/syncthing-game-saves). El historial de versiones es el que guarde tu nube.

## Game Save Manager (GSM)

Pese al nombre, no es el mismo programa que el de arriba. GSM, de dyang886, es una aplicación para Windows con licencia GPL-3.0 que encuentra los juegos instalados en Steam, Epic, Battle.net y otros launchers con la base de datos de PCGamingWiki, guarda por cada juego una serie de copias locales que rota con el límite que tú fijes, y se lleva todo el historial a un PC nuevo en un archivo `.gsmr` que exportas. Hay incluso un tercer homónimo: el game-save-manager de mcthesw, popular en comunidades chinas, que copia de forma programada las carpetas que añades a mano, con WebDAV para tener una copia fuera de la máquina.

**Mejor si:** juegas en un solo PC con Windows y quieres copias locales manuales o programadas casi sin configurar nada, además de una exportación fácil a otra máquina.

**Dónde se queda:** no sincroniza entre dispositivos: el segundo PC recibe tus partidas cuando exportas un archivo y lo importas allí. Solo Windows.

## SaveState

SaveState, de Matteo842, es un gestor de copias con licencia GPL-3.0 para Windows y Linux, con una app aparte para Android. Sueltas encima el acceso directo de un launcher y encuentra la carpeta de partidas, y su soporte de emuladores es muy completo: RetroArch, Dolphin, las tarjetas de memoria de PCSX2, xemu y más de veinte emuladores más. Las copias son archivos `.zip` comprimidos que rotan, y una sincronización opcional los lleva a Google Drive, WebDAV, FTP, una carpeta de red o Git.

**Mejor si:** quieres una herramienta de archivos de copia amable, con mucha cobertura de emuladores, y no te importa restaurar a mano en la otra máquina.

**Dónde se queda:** está pensada alrededor de archivos de copia, no de la partida viva. La sincronización mueve esos archivos entre máquinas, pero ponerlos en la carpeta del juego en el otro lado sigue siendo una restauración que lanzas tú. No hay versión para macOS.

## EmuSync

EmuSync es una herramienta de sincronización con licencia GPL-3.0 para partidas de PC y de emuladores, pensada primero para un PC con Windows y una Steam Deck. Asocias la ubicación de las partidas de cada juego, en cada dispositivo, a un único punto de sincronización en tu propio Google Drive, Dropbox u OneDrive, o en una carpeta compartida, y sincroniza sola o cuando se lo pides. Un plugin de Decky enseña el estado en el modo Juego.

**Mejor si:** juegas entre un PC con Windows y una Deck y quieres tus partidas en una nube que ya tienes.

**Dónde se queda:** la nube guarda el estado actual, y sus copias y restauraciones son locales de cada dispositivo, no un historial compartido entre ellos. No está probada en macOS, y la última versión es de febrero de 2026.

## Aletheia

Una de las más recientes, AGPL, y va justo a la parte que las demás cubren a medias: los lanzadores. Heroic, itch.io, Lutris, Steam, GOG Galaxy y Xbox, en Windows, Linux y macOS.

**Mejor si:** tu biblioteca está repartida entre lanzadores que otras herramientas detectan mal, sobre todo Xbox/Game Pass y Heroic.

**Dónde se queda:** es un proyecto joven con un alcance deliberadamente estrecho. Copiar y restaurar es todo el conjunto de funciones; no hay una nube versionada detrás.

## SaveSync

La comercial, se vende en Steam como pago único y está centrada en Windows. Su truco es que no apunta a ti-en-dos-PC, sino al cooperativo: las partidas van a entradas privadas y no listadas del Steam Workshop para que un amigo pueda bajarse tu mundo de Valheim o de Factorio, y además hay sincronización por red local.

**Mejor si:** el problema que resuelves es "mi amigo hospeda y necesito su partida", no "que mis partidas me sigan".

**Dónde se queda:** código cerrado, Windows, atado a Steam como transporte, y una lista de juegos cooperativos soportados en vez de todo lo que tengas.

## Tachyon

El nombre más nuevo de la lista, en beta gratuita para Windows. Tachyon detecta las partidas de más de 5.000 juegos de PC, las sincroniza a través de su propia nube y guarda un historial de versiones con varias «líneas temporales».

**Lo mejor si:** estás en Windows, quieres algo que funcione nada más instalarlo y no te importa que sea una beta de código cerrado.

**Dónde se queda:** de momento solo Windows (Linux y macOS aparecen como «próximamente»), así que aún no hay Steam Deck; sin código fuente publicado; sin forma de usar tu propio servidor. El precio tras la beta no se ha anunciado.

## Plugins para Steam Deck (Decky)

En la propia Deck, varios plugins de Decky Loader cubren parte del trabajo desde el modo Juego. Decky Cloud Save sincroniza carpetas con OneDrive, Google Drive o Dropbox mediante rclone al cerrar un juego; su autor ya no lo mantiene y remite a dos sucesores, Decky Ludusavi (una interfaz de Ludusavi para el modo Juego) y SDH-GameSync (un fork que baja las partidas al abrir cada juego y las sube al cerrarlo). Steamback guarda en local las diez instantáneas más recientes de los juegos que usan Steam Cloud, tomadas al salir.

Hoard también incluye su propio [plugin para Decky Loader](/download#decky): el motor de sincronización ya corre automáticamente en segundo plano sin él, y el plugin añade notificaciones en modo Juego (subidas, restauraciones y fallos), la lista de juegos con su estado, copias, restauración de cualquier versión, pausa, detección de juegos nuevos y actualizaciones.

**Mejor si:** juegas sobre todo en la Deck y quieres algo que se maneje sin salir del modo Juego.

**Dónde se queda:** los plugins de terceros solo funcionan en la Deck, y la parte de llevar las partidas a otro dispositivo depende de otra cosa: rclone y tu nube, Ludusavi o el propio Steam Cloud. Las instantáneas de Steamback se quedan en la Deck y solo cubren juegos con Steam Cloud.

## Un apunte sobre EmuDeck

EmuDeck sale en estas conversaciones y no es un competidor en el sentido normal: es un instalador y configurador de emuladores para Steam Deck, y la sincronización que ofrece es una comodidad añadida a ese trabajo (Rclone contra una nube de disco, solo para partidas de emulador). Se solapa con las herramientas de arriba sin ser lo mismo: EmuDeck te deja los emuladores montados, mientras Hoard cuida las partidas de toda tu biblioteca (tanto juegos de PC como emuladores). Hay gente que usa EmuDeck junto a Hoard, y es un montaje sensato, no redundante.

## El detalle que decide la sincronización Steam Deck ↔ PC

Conviene saberlo elijas la herramienta que elijas. La partida en la nube de un juego de Steam vive en `<AppID>/remote/`, y la carpeta de *encima* guarda `remotecache.vdf`, el estado de logros, estadísticas y contadores de horas jugadas, cosas que legítimamente son distintas entre tu Deck y tu sobremesa.

Sincroniza la carpeta padre y tendrás un conflicto permanente entre dos máquinas que nunca discreparon sobre una sola partida. Hoard rastrea `remote/`, no la carpeta padre. A cualquier herramienta a la que le señales una carpeta a mano se le puede decir lo mismo, y es lo primero que hay que mirar cuando un montaje de sincronización marca conflictos sin motivo aparente.

## Lo que Hoard no hace

- **Sincronizar sin servidor.** Hoard siempre hace backup y sincroniza a través de un servidor: **Hoard One** (nube gestionada gratuita en la UE, sin configurar nada) o tu propio servidor autoalojado. Es justo lo que permite que el otro dispositivo esté apagado y lo que deja una copia fuera del equipo que sobrevive a un fallo de disco. Si no quieres servidor ni servicio en segundo plano en ningún caso, Ludusavi (solo local) u OpenSave (punto a punto) están hechos para eso.
- **Compartir mundos de cooperativo.** Pasarle un mundo a un amigo es para lo que está hecho SaveSync; Hoard cuida tus propias partidas.
- **Fusionar dos partidas que han divergido.** Ninguna herramienta puede unir dos partidas en una. Hoard guarda las dos como versiones, en todas tus máquinas, y eliges tú.

## La distinción entre Hoard One y autoalojarse

Las comparativas sobre Hoard casi siempre mezclan las dos cosas y acaban diciendo que Hoard «es de pago» o «tiene límites». Las dos formas son gratis, open source y genuinamente distintas:

- **Hoard One** es la nube gestionada opcional en la UE que recomendamos a todo el mundo: inicias sesión y listo, sin montar nada. Incluye **2 GB, 3 dispositivos, juegos ilimitados e historial completo gratis** (sin tarjeta), y gracias a la deduplicación por hash de contenido y la compresión zstd, la mayoría de jugadores nunca llena esos 2 GB. Pro (1,99 €/mes, 100 GB, dispositivos ilimitados) es totalmente opcional si necesitas mucho más espacio.
- **Un Hoard autoalojado es tuyo por completo.** Levantas `hoard-server` en tu PC o en tu NAS y tus partidas van de tu máquina a tu disco o a almacenamiento compatible con S3. **No hay cuenta con nosotros, ni telemetría hacia nosotros, ni cupo, ni relé**: no pasa nada por nuestros servidores, porque no hay nada nuestro en el camino. No podemos ver una partida, ni el nombre de un juego, ni un correo, porque nada de eso nos llega. Si Hoard One cerrara mañana, un montaje autoalojado seguiría igual.

El mismo código, la misma detección. Lo que cambia es de quién es el almacenamiento, y un ajuste por defecto: un servidor autoalojado va podando las versiones antiguas con el tiempo, salvo que lo desactives. Y siendo exactos en un detalle: tu servidor sí tiene sus propios accesos (un usuario y un token por dispositivo), pero viven en tu base de datos, no en la nuestra.

## Entonces cuál elegir

Para casi todo el mundo, **Hoard es la opción número 1**: copias automáticas cada vez que el juego guarda (también en un solo PC), historial completo verificado con SHA-256, sincronización entre Windows, Linux, macOS y Steam Deck con la otra máquina apagada, y una **nube gestionada gratuita en la UE (Hoard One)** que ninguna otra herramienta open source de partidas ofrece, además de autoalojamiento sin límites cuando quieras. [Descarga Hoard](/download), entra en Hoard One Free o lee [cómo montarlo en tu servidor con Docker](/guides/self-host-hoard).

Elige otra herramienta solo si tienes un requisito muy concreto:

- **Ludusavi (n.º 2):** buscas estrictamente copias locales manuales sin ningún servicio en segundo plano ni servidor, o ya tienes montado tu flujo con Rclone y Playnite. Mira la [comparativa completa entre Hoard y Ludusavi](/guides/ludusavi-alternative).
- **OpenSave o Syncthing:** rechazas cualquier servidor (incluso el tuyo propio) y tus dispositivos suelen estar encendidos a la vez.
- **SaveSync:** necesitas compartir mundos cooperativos con amigos mediante Steam Workshop.
- **Game Backup Monitor o GSM:** solo quieres archivos locales en un único PC con Windows sin sincronización multiplataforma.

## Comparativas una a una

Cada una entra más a fondo que el bloque de arriba, incluido cuándo encaja la otra herramienta:

- [Hoard frente a Ludusavi](/guides/ludusavi-alternative)
- [Hoard como alternativa a Steam Cloud](/guides/steam-cloud-alternative)
- [Sincronización punto a punto frente a un servidor tuyo](/guides/opensave-alternative)
- [Syncthing para partidas: qué se rompe](/guides/syncthing-game-saves)
- [Hoard frente a GameSave Manager y los otros Game Save Manager](/guides/game-save-manager-alternative)
- [Sustituir OpenCloudSaves ahora que está archivado](/guides/opencloudsaves-alternative)
- [Una alternativa gratis a SaveSync](/guides/savesync-alternative)

## Ten en cuenta que estas herramientas cambian rápido

Las herramientas de sincronización de partidas evolucionan rápido, así que las funciones, emuladores compatibles o límites de esta página pueden quedar desactualizados entre versiones. Consulta las [últimas versiones de Hoard](https://github.com/rleeon/hoard/releases) para ver qué ha cambiado. La forma más fiable de comprobar si Hoard encaja con tu equipo es [probarlo tú mismo](/download): la app, la CLI y el servidor son gratis y de código abierto (AGPL-3.0), Hoard One Free no pide tarjeta y el self-hosting no tiene cuotas.

<!-- faq -->

## Preguntas frecuentes

### ¿Cuál es la mejor app para hacer backup de partidas guardadas?

**Hoard** es la opción más completa tanto para backup en un solo PC como para sincronización entre equipos: es gratis y de código abierto (AGPL-3.0), hace copia automáticamente cada vez que el juego guarda (no solo cuando te acuerdas de pulsar un botón), verifica cada fichero con SHA-256, conserva un historial deduplicado en Windows, Linux, macOS y Steam Deck, e incluye una nube gestionada gratis en la UE (**Hoard One**, 2 GB, 3 dispositivos, sin tarjeta) o autoalojamiento sin límites. **Ludusavi** es la segunda mejor opción si buscas específicamente copias locales manuales en tu disco sin servicio en segundo plano ni servidor.

### ¿Hoard es de pago o tiene límites? ¿Bastan los 2 GB de Hoard One Free?

Hoard es **gratis y de código abierto (AGPL-3.0)** en la app de escritorio, la CLI, el plugin de Decky y el servidor. La nube gestionada (**Hoard One**) es opcional, recomendada para no tener que configurar nada, e incluye un **plan gratis (2 GB, 3 dispositivos, historial completo, sin tarjeta)** que ninguna otra herramienta open source de partidas ofrece lista para usar. Como la mayoría de partidas ocupan entre kilobytes y unos pocos megas y Hoard deduplica cada versión por hash de contenido (guardando una sola vez los ficheros que no cambian y reduciendo el espacio **entre 10x y 100x** a lo largo del historial, junto con compresión zstd en transferencias y en disco autoalojado), la mayoría de jugadores funciona sin tocar el tope de 2 GB. El plan Pro (1,99 €/mes, 100 GB, dispositivos ilimitados) es completamente opcional, y autoalojarlo no tiene límite alguno de espacio ni dispositivos.

### ¿Cuál de estas herramientas guarda historial de versiones?

Hoard conserva cada partida como una versión deduplicada y verificada con SHA-256 a la que puedes volver en cualquier máquina. Ludusavi, GSM y SaveState guardan copias locales versionadas o rotativas, y OpenSave guarda instantáneas en tus dispositivos. La mayoría del resto sincroniza o copia el estado actual, lo que significa que una partida corrupta se propaga fielmente a tu otra máquina.

### ¿Cuál funciona sin servidor ni cuenta?

Ludusavi con copias locales, y herramientas punto a punto como OpenSave o Syncthing. Hoard tampoco necesita cuenta con nosotros ni envía nada a nuestros servidores si autoalojas `hoard-server` en tu propio PC o NAS.

### ¿Cuál sincroniza con mi otro dispositivo apagado?

Cualquiera que guarde la partida en algún sitio que no sean tus dispositivos: Hoard, a través de Hoard One o de tu propio servidor, y las herramientas que escriben en una nube, como EmuSync o Ludusavi con Rclone. La sincronización punto a punto (OpenSave sin su espejo, Syncthing) necesita los dos dispositivos encendidos a la vez.

### ¿Cuál cubre juegos que no están en Steam?

Todos los gestores dedicados de partidas de aquí, porque localizan los saves con la base de datos comunitaria de PCGamingWiki y no a través de una tienda. Hoard va más allá con 10 señales de detección, incluidos launchers, prefijos de Proton/Wine, procesos en ejecución, barrido de disco y presets para 21 emuladores. La excepción es Steam Cloud: solo cubre juegos de Steam cuyo desarrollador lo activó.

### ¿Tengo que quedarme con una sola?

No, aunque Hoard cubre tanto el backup automático fuera del equipo como la sincronización entre dispositivos en una sola app. Si además quieres un archivo manual en frío en un USB, puedes usar una herramienta local junto a Hoard. La única regla es no apuntar nunca una a la carpeta de copias de la otra, o acabas sincronizando un espejo desfasado en vez de tu partida real.

### ¿Cuál es el detalle que rompe la mayoría de montajes caseros?

Sincronizar la carpeta que está por encima de `<AppID>/remote/` en el `userdata` de Steam. La padre guarda `remotecache.vdf` y ficheros de logros y tiempo jugado que deben ser distintos en cada máquina, así que cada arranque parece un conflicto aunque no se haya movido ninguna partida.
