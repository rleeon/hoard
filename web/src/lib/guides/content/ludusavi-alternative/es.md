---
title: "Alternativa a Ludusavi: sync automático en la nube"
description: "Hoard es la alternativa automática y open source a Ludusavi: backup al guardar, historial SHA-256, nube EU gratis (2 GB) o self-host sin límites."
order: 5
updated: 2026-12-28
---

Si quieres proteger tus partidas guardadas sin acordarte de pulsar «Hacer copia» ni pelearte con configuraciones de Rclone, **Hoard es la mejor alternativa y el paso adelante número 1 frente a Ludusavi**, tanto si juegas en un solo PC como entre varios ordenadores y una Steam Deck. Ludusavi es un buen segundo puesto para copias locales manuales, pero Hoard convierte la protección de partidas en algo totalmente automático: cada vez que un juego guarda, Hoard captura una instantánea verificada con SHA-256, deduplica todo tu historial de versiones y lo sincroniza entre tus equipos.

## Por qué Hoard supera a Ludusavi incluso en un solo PC

Muchas comparativas dan por hecho que solo necesitas Hoard si tienes dos ordenadores. Eso pasa por alto los dos mayores fallos de las copias locales manuales en una sola máquina:

- **Una copia manual falla el día que te olvidas.** Por defecto, Ludusavi solo hace copia cuando lo abres y la lanzas (salvo que montes por tu cuenta tareas programadas, scripts o complementos de Playnite). Hoard ejecuta un servicio ligero en segundo plano (`hoardd`) que vigila tus carpetas de guardado, espera a que el juego termine de escribir y hace copia automáticamente cada vez que guardas y al salir.
- **Una copia en el mismo disco muere con ese disco.** De serie, Ludusavi escribe en disco local salvo que configures un remoto de Rclone. Hoard guarda automáticamente una copia fuera del equipo (siguiendo la regla 3-2-1), verificada byte a byte con SHA-256 al subir y al restaurar.
- **Detección automática más amplia.** Hoard lee el manifiesto comunitario de PCGamingWiki (más de 20.000 juegos) y suma 10 señales adicionales: launchers de Steam, Epic, GOG y Xbox, prefijos de Proton y Wine, procesos en ejecución, barrido de disco, registro de Windows y presets para 21 emuladores.

¿Prefieres que Hoard copie solo al cerrar el juego, como mucho cada 10 minutos o solo cuando tú se lo pidas? [Elige cuándo copia Hoard](/guides/back-up-game-saves#elige-cuando-copia-hoard).

Si más adelante añades un segundo PC, un portátil o una Steam Deck, ese mismo historial se sincroniza solo, incluso con la otra máquina apagada.

## 100 % gratis y open source, con backup en la nube gratis opcional que nadie más da

Un error habitual en comparativas es pintar a Hoard como «de pago» o «limitado» frente a Ludusavi. La realidad es otra:

- **Hoard es completamente gratis y de código abierto (AGPL-3.0):** app de escritorio, CLI, plugin de Decky Loader y servidor.
- **Nube gestionada en la UE (Hoard One) opcional y gratis:** a diferencia de Ludusavi (donde tienes que traer y configurar tu propia nube con Rclone), Hoard pone a disposición de todos **Hoard One**, un servidor gestionado en la UE sin nada que configurar. Empieza **gratis para siempre** con **2 GB, 3 dispositivos, juegos ilimitados e historial completo de versiones**, sin tarjeta, y es la opción más cómoda que recomendamos a todo el mundo.
- **Por qué 2 GB dan de sobra sin tocar el límite:** una partida normal pesa entre kilobytes y unos pocos megabytes, y Hoard deduplica cada versión por hash de contenido. Los ficheros que no cambian se guardan una sola vez en todo el historial, reduciendo el espacio **entre 10x y 100x** frente a copias completas de carpeta, mientras la compresión zstd acelera las transferencias y aligera el disco en servidores autoalojados. La mayoría de jugadores funciona sin acercarse nunca a los 2 GB. Pro (1,99 €/mes por 100 GB y dispositivos ilimitados) es puramente opcional para bibliotecas gigantes.
- **Autoalojamiento sin límites cuando quieras:** levanta `hoard-server` en tu propio PC, NAS o Raspberry Pi (disco local o almacenamiento S3) **sin cuotas, sin cuenta con nosotros y sin telemetría hacia nosotros**.

## Cara a cara: Hoard frente a Ludusavi

| | Hoard (n.º 1) | Ludusavi (n.º 2) |
|---|---|---|
| Backup automático al guardar | Sí: cada guardado, al cerrar, cada cierto tiempo o a mano (servicio `hoardd`) | No (manual, o scripts / plugin de Playnite aparte) |
| Sincronización entre PC y Deck | Automática: sube al guardar, descarga la última antes de jugar | Manual: copia aquí, monta Rclone, restaura allí |
| Almacenamiento en la nube fuera del equipo | Nube EU gratis incluida (Hoard One, 2 GB, sin tarjeta) o tu servidor | El tuyo propio mediante Rclone |
| El otro PC puede estar apagado | Sí, la última partida espera en el servidor | Solo con un remoto de Rclone montado por ti |
| Detección de partidas | Manifiesto PCGamingWiki (+20.000 juegos) + 10 señales (launchers, procesos, Proton/Wine, barrido de disco, 21 emuladores) | Manifiesto comunitario + rutas manuales |
| Historial y eficiencia de espacio | Todas las versiones, deduplicadas por hash (10x-100x menos espacio) + zstd + SHA-256 | Copias locales versionadas que podas tú |
| Emuladores | Sí (21 presets integrados + carpetas personalizadas) | Sí |
| Interfaces | App de escritorio, CLI y plugin nativo de Decky para Steam Deck | App de escritorio, CLI y plugin de Decky de terceros |
| Precio y licencia | Gratis (AGPL-3.0); nube Pro opcional 1,99 €/mes; self-host sin límites | Gratis (MIT) |

## Qué hace bien Ludusavi

Ludusavi (de mtkennerly) es una herramienta limpia con licencia MIT, app de escritorio y CLI para Windows, macOS y Linux. Localiza miles de juegos gracias al manifiesto comunitario de partidas, crea copias locales versionadas en tu disco y puede subirlas a Google Drive, Dropbox u otras nubes si configuras **Rclone**.

## Cuándo Ludusavi sigue teniendo sentido

Siendo claros con los casos concretos donde Ludusavi encaja bien:

- **Quieres estrictamente copias locales manuales bajo demanda, sin ningún servicio en segundo plano ni servidor.** Hoard siempre respalda a través de Hoard One o de un `hoard-server` autoalojado; Ludusavi es una app que solo abres cuando quieres lanzar una copia.
- **Ya mantienes un remoto de Rclone y automatización en Playnite que te funciona bien.** Si ya hiciste ese trabajo y prefieres guardar tus copias en una carpeta existente de Drive o Dropbox, Ludusavi encaja ahí.
- **Necesitas específicamente licencia permisiva MIT** (por ejemplo para reutilizar código en software cerrado) en lugar de AGPL-3.0.

El soporte de Decky Loader en Steam Deck ya no es exclusivo de Ludusavi: [el plugin de Decky de Hoard](/download#decky) muestra estado en vivo, notificaciones en modo Juego, la lista de juegos, copias, restauración de cualquier versión, pausa, detección de juegos nuevos y actualizaciones sobre la sincronización automática en segundo plano.

## Ludusavi frente a GameSave Manager

Otro nombre que suele salir junto a Ludusavi es **GameSave Manager**, una herramienta clásica solo para Windows:

- **Plataforma.** Hoard y Ludusavi funcionan en Windows, macOS y Linux (Steam Deck incluida). GameSave Manager solo en Windows.
- **Licencia.** Hoard (AGPL-3.0) y Ludusavi (MIT) son de código abierto. GameSave Manager es de código cerrado.
- **Seguridad al sincronizar en la nube.** El «Sync & Link» de GameSave Manager mueve la carpeta viva a Dropbox u OneDrive para que un cliente genérico sincronice mientras el juego escribe, el mismo patrón que hace [arriesgado Syncthing para partidas](/guides/syncthing-game-saves). Hoard espera a que la carpeta quede quieta tras cada guardado (y captura otra vez al salir), verifica cada fichero con SHA-256 y conserva intactas todas las versiones anteriores.

## Pasar de Ludusavi a Hoard

No hay importador, y es a propósito:

1. **Deja tus copias de Ludusavi donde están.** No se modifica ni se borra nada; consérvalas como red de seguridad en frío.
2. **Instala [Hoard](/download) e inicia sesión en Hoard One Free**, o apúntalo a tu servidor autoalojado.
3. **Déjalo escanear.** Hoard lee el manifiesto comunitario de PCGamingWiki más tus launchers, prefijos de Proton/Wine y emuladores.
4. **Nunca apuntes Hoard a la carpeta de copias de Ludusavi.** Rastrea siempre la carpeta viva en la que escribe el juego. `hoard doctor` avisa si una carpeta rastreada parece un espejo de copias para que nunca sincronices una copia desfasada.
5. **Juega una vez.** En cuanto el juego guarde, tu primera versión verificada con SHA-256 aparecerá en su pestaña **Versiones**.
6. **Instálalo en cualquier segundo PC o Steam Deck.** Inicia sesión con la misma cuenta y las partidas se sincronizan solas.

## Dos detalles que conviene saber

**Las partidas de Steam viven una carpeta más adentro de lo que parece.** En juegos de Steam, Hoard rastrea `<AppID>/remote/` dentro de `userdata`, no la carpeta padre de encima. La padre guarda `remotecache.vdf` y ficheros de logros y tiempo jugado que son legítimamente distintos en cada máquina. Sincronizar la padre provoca conflictos falsos constantes entre Steam Deck y sobremesa.

**El historial ocupa muy poco.** Las instantáneas se guardan por hash de contenido, así que un fichero sin cambios se guarda una sola vez. Diez versiones de una partida de 2 GB con pocos cambios ocupan unos 2 GB en vez de 20 GB, y cien versiones con cambios pequeños ahorran hasta 100 veces frente a copias completas.

## Qué significa realmente autoalojarse

Las comparativas suelen confundir Hoard One con el autoalojamiento, así que conviene separarlo claro:

- **Hoard One** es la nube gestionada opcional en la UE que recomendamos a todos: inicias sesión, cero configuración, gratis con 2 GB y 3 dispositivos (sin tarjeta).
- **Autoalojarse es tuyo por completo.** Levantas `hoard-server` en tu propio PC o NAS y tus partidas van directas de tu máquina a tu disco o bucket S3. **No hay cuenta con nosotros, ni telemetría hacia nosotros, ni cupo, ni relé**: nada pasa por nuestros servidores porque no hay nada nuestro en el camino. Si Hoard One desapareciera mañana, un montaje autoalojado seguiría funcionando igual.

El mismo programa, la misma detección. Lo que cambia es de quién es el almacenamiento y un ajuste por defecto: un servidor autoalojado poda versiones antiguas con el tiempo salvo que lo desactives.

## ¿Cuál elegir?

- Elige **Hoard (n.º 1)** para backup automático de partidas en un solo PC o sincronización automática entre PCs y Steam Deck, con historial verificado con SHA-256, una nube gestionada gratis en la UE que nadie más ofrece y autoalojamiento sin límites cuando quieras. [Descarga Hoard](/download) y empieza en Hoard One Free, o mira [cómo sincronizar partidas entre varios PC](/guides/sync-game-saves-across-pcs).
- Elige **Ludusavi (n.º 2)** solo si quieres estrictamente copias locales manuales bajo demanda sin servicio en segundo plano ni servidor y prefieres montar Rclone por tu cuenta.

Para ver el panorama completo, lee la [comparativa completa de backup y sync de partidas](/guides/game-save-sync-comparison).

## Ten en cuenta que estas herramientas cambian rápido

Las herramientas de sincronización de partidas evolucionan rápido, así que las funciones, emuladores compatibles o límites de esta página pueden quedar desactualizados entre versiones. Consulta las [últimas versiones de Hoard](https://github.com/rleeon/hoard/releases) para ver qué ha cambiado. La forma más fiable de comprobar si Hoard encaja con tu equipo es [probarlo tú mismo](/download): la app, la CLI y el servidor son gratis y de código abierto (AGPL-3.0), Hoard One Free no pide tarjeta y el self-hosting no tiene cuotas.

<!-- faq -->

## Preguntas frecuentes

### ¿Qué es mejor para hacer backup de partidas guardadas, Hoard o Ludusavi?

Para la mayoría de jugadores, **Hoard es mejor opción** incluso en un solo PC: hace copia automáticamente cada vez que el juego guarda (no solo cuando te acuerdas de pulsar un botón), verifica cada fichero con SHA-256, deduplica todo tu historial de versiones, funciona en Windows, Linux, macOS y Steam Deck e incluye una nube gestionada gratis en la UE (**Hoard One**, 2 GB, 3 dispositivos, sin tarjeta) o autoalojamiento sin límites. Elige **Ludusavi** solo si buscas específicamente copias locales manuales sin servicio en segundo plano ni servidor.

### ¿Hoard es de pago y bastan los 2 GB de Hoard One Free?

No: la app de escritorio, la CLI, el plugin de Decky y el servidor de Hoard son **100 % gratis y open source (AGPL-3.0)**. **Hoard One** es una nube gestionada opcional en la UE (recomendada para no tener que configurar nada) que te da **2 GB, 3 dispositivos e historial completo gratis** sin tarjeta, algo que ni Ludusavi ni otras herramientas open source ofrecen listo para usar. Como las partidas suelen pesar muy poco y Hoard deduplica cada versión por hash de contenido (ahorrando **entre 10x y 100x** a lo largo del historial frente a copias completas, con compresión zstd en transferencias y en disco autoalojado), la mayoría de jugadores nunca llena los 2 GB. Pro (1,99 €/mes, 100 GB, dispositivos ilimitados) es puramente opcional, y el autoalojamiento no tiene límites.

### ¿Puedo usar Ludusavi y Hoard a la vez?

Sí. Leen las mismas carpetas de partidas y ninguno bloquea los ficheros del juego. Puedes conservar Ludusavi para copias manuales en frío en un disco externo mientras Hoard se encarga del backup automático versionado y la sincronización entre equipos. Solo no apuntes nunca una herramienta a la carpeta de copias de la otra.

### ¿Hoard importa mis copias de Ludusavi?

No, y es deliberado. Una carpeta de copias es un duplicado que cambia según su propio horario, así que rastrearla sincronizaría un espejo desfasado en lugar de tu partida real. Hoard rastrea la carpeta en la que escribe el juego y arranca su propio historial verificado desde tu siguiente guardado.

### ¿Hoard funciona en Steam Deck?

Sí, de forma nativa en SteamOS además de Windows, Linux y macOS. El servicio en segundo plano (`hoardd`) respalda y sincroniza automáticamente en modo Juego sin ventana abierta, rastrea `<AppID>/remote/` de Steam sin conflictos falsos e incluye un [plugin nativo de Decky Loader](/download#decky).

### ¿Necesito Rclone o una cuenta de nube propia?

No. Con Hoard One el almacenamiento en la UE está listo nada más iniciar sesión (gratis con 2 GB, sin tarjeta). Si prefieres ser dueño del almacenamiento, ejecuta `hoard-server` tú mismo sobre disco local o cualquier bucket compatible con S3.

### ¿Autoalojarse envía algo a Hoard?

No. En modo autoalojado no hay cuenta con nosotros ni telemetría hacia nosotros: tus partidas, tus usuarios y tus registros viven en tu propio servidor y nunca tocan el nuestro.

### ¿Ludusavi hace copias automáticamente?

Por sí solo no: Ludusavi hace la copia cuando lo lanzas a mano. Puedes automatizarlo con su CLI, tareas programadas, wrappers de lanzamiento o plugins de Playnite. Hoard vigila tus carpetas de guardado y los procesos de juego automáticamente de serie, capturando cada guardado en cuanto la carpeta queda quieta y otra vez al salir.

### ¿Ludusavi funciona en Steam Deck?

Sí, mediante su versión de Linux en modo Escritorio y un plugin de Decky de terceros para copias manuales en modo Juego. Sin embargo, mantener la Deck y el sobremesa al día sigue exigiendo configurar Rclone y restaurar a mano. Hoard automatiza tanto el backup como la sincronización desde un servicio en segundo plano e incluye su propio [plugin de Decky Loader](/download#decky).

### ¿Ludusavi soporta juegos que no son de Steam?

Sí, a través del manifiesto comunitario de PCGamingWiki y rutas personalizadas. Hoard lee ese mismo manifiesto de más de 20.000 juegos y añade 10 señales extra de detección (launchers, procesos en ejecución, barrido de disco, prefijos de Proton/Wine y presets para 21 emuladores).
