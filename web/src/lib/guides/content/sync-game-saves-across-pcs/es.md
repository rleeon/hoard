---
title: "Cómo sincronizar partidas guardadas entre varios PC"
description: "Juega en tu sobremesa, tu portátil y tu Steam Deck sin perder progreso: sincroniza tus partidas entre PC automáticamente, con historial. Paso a paso."
order: 2
updated: 2026-12-28
---

Si juegas en más de un ordenador —un sobremesa en casa y un portátil de viaje— Hoard mantiene tus partidas sincronizadas para que siempre retomes donde lo dejaste.

## Cómo funciona la sincronización

Hoard sube cada partida a tu nube y descarga la última versión en tus otros equipos. Cuando terminas de jugar en un PC, la partida más reciente te espera en el siguiente.

Las partidas se sincronizan entre dispositivos de una de estas dos maneras. La nube de una tienda (Steam Cloud, Epic, GOG) sube al salir los ficheros que el juego declara y los baja antes de arrancar, pero solo en los juegos cuyo desarrollador la activó, solo dentro del launcher de esa tienda y solo la última copia. Una herramienta de sincronización trabaja sobre la propia carpeta de partidas, así que da igual de dónde venga el juego.

Hoard es de las segundas. Paso a paso:

1. Vigila la carpeta de partidas de cada juego. Cuando el juego guarda y la carpeta lleva unos segundos quieta, Hoard sube los ficheros que han cambiado, comprimidos, a tu servidor: Hoard One o el tuyo.
2. Lo hace otra vez al cerrar el juego.
3. Tus otros equipos ven la versión nueva y la descargan antes de que juegues en ellos. No hace falta que estén encendidos a la vez: la última partida espera en el servidor.
4. Cada subida es una versión del historial, así que la copia que se sincronizó nunca es la única.

¿Prefieres que Hoard copie solo al cerrar el juego, como mucho cada 10 minutos o solo cuando tú se lo pidas? [Elige cuándo copia Hoard](/guides/back-up-game-saves#elige-cuando-copia-hoard).

## Configura la sincronización

1. Instala **Hoard** en cada PC en el que juegues (Windows, macOS o Linux).
2. Inicia sesión con la **misma cuenta** en cada equipo, o conéctalos al mismo servidor autoalojado.
3. Añade los mismos juegos a tu **Colección** en cada PC. Hoard los empareja por juego, así que una partida guardada en uno aparece en los demás.
4. Mantén el **modo automático** activado. Hoard sube cada vez que el juego guarda y descarga la última versión antes de empezar.

## ¿Vienes de Ludusavi?

Ludusavi hace copias locales manuales y puede subirlas a una nube mediante Rclone, pero tanto la automatización como la sincronización entre equipos son artesanales: tienes que programar copias, configurar un remoto de Rclone y acordarte de restaurar en el otro PC antes de jugar.

Hoard automatiza todo el flujo de serie. Combina el manifiesto comunitario de PCGamingWiki (más de 20.000 juegos) con 10 señales de detección, sube automáticamente cada vez que el juego guarda y descarga la última versión antes de empezar, con historial deduplicado verificado con SHA-256 en todos los PC de tu cuenta. Sin remotos de Rclone, sin scripts, con nube gratuita en la UE incluida (**Hoard One Free**, 2 GB, 3 dispositivos, sin tarjeta) y autoalojamiento sin límites cuando quieras. Mira la [comparativa completa Hoard frente a Ludusavi](/guides/ludusavi-alternative).

## Evitar conflictos

Hoard tiene en cuenta los conflictos: compara las fechas de modificación y guarda una copia local de cualquier partida que reemplaza, así que una sincronización nunca destruye progreso en silencio. Si un juego sigue abierto o la partida se tocó hace pocos segundos, Hoard espera.

## Steam Deck y sobremesa

El montaje de dos máquinas más habitual es también el que más se rompe cuando se monta a mano, y casi siempre por el mismo motivo.

En Windows, la partida de un juego puede estar en `Documentos\My Games\…` o dentro del `userdata` de Steam. En una Steam Deck, ese mismo juego de Windows corre bajo Proton, así que su partida vive dentro de un prefijo de compatibilidad: `steamapps/compatdata/<AppID>/pfx/drive_c/users/steamuser/…`. Dos rutas muy distintas, un solo juego, un solo progreso. Hoard lee los prefijos de Proton además de las ubicaciones nativas y empareja lo que encuentra por juego, así que la partida de la Deck y la del sobremesa pasan a ser dos versiones de un mismo historial en vez de dos carpetas sin relación.

El detalle que decide si esto funciona: en los juegos de Steam, Hoard rastrea `<AppID>/remote/` dentro de `userdata`, **no** la carpeta de encima. La carpeta padre guarda además `remotecache.vdf` y ficheros de logros y de tiempo jugado propios de cada máquina, que deben ser distintos entre tu Deck y tu sobremesa. Si sincronizas la padre, cada arranque parece un conflicto aunque no se haya movido ninguna partida. Ese único error es lo que hace que la mayoría de los montajes caseros entre Deck y PC parezcan estropeados.

## Juegos que Steam Cloud no cubre

Si todos los juegos a los que juegas soportaran Steam Cloud, no necesitarías nada de esto. En la práctica:

- **Juegos de cualquier sitio que no sea Steam.** GOG, Epic, itch, Battle.net, la app de Xbox y todo lo que hayas instalado a mano.
- **Juegos de Steam en los que el desarrollador nunca lo activó**, o lo activó sólo para una plataforma.
- **Emuladores.** RetroArch, Dolphin, PCSX2, RPCS3 y compañía guardan donde les parece, y Steam no sabe nada de eso.
- **Juegos que escriben fuera de la carpeta que vigila Steam**, que son más de los que imaginas.

A Hoard le da igual quién publicara el juego o de dónde venga: rastrea la carpeta que cambia cuando juegas.

## Cuando dos PC tocan la misma partida

Juegas en el portátil sin dejar que el sobremesa termine de sincronizar y tienes el problema clásico: dos partidas, las dos más nuevas que la última versión común.

Hoard nunca sobrescribe a ciegas. Compara fechas de modificación, guarda una copia local de lo que reemplaza, y espera mientras haya un juego abierto o la partida se haya tocado en los últimos segundos: un fichero que se está escribiendo no es un fichero que quieras subir a medias. Todas las versiones anteriores siguen en el historial de la nube, así que equivocarte de versión cuesta dos clics y no un fin de semana.

El límite honesto: **Hoard no fusiona dos partidas divergentes.** Ninguna herramienta puede — un fichero de partida es opaco, y no existe una forma correcta de mezclar dos tardes distintas de juego. Lo que te da a cambio es todas las versiones, en todas las máquinas, y la posibilidad de elegir.

## ¿Se sincronizan los ajustes entre PC?

Las partidas sí. Los ajustes, por defecto, no, y es a propósito. La Steam Deck lo deja claro: funciona a 1280×800 con una GPU de portátil, mientras que tu sobremesa quizá vaya a 4K con algo mucho más grande. Copia el `graphics.ini` del sobremesa a la Deck y el juego arranca con una resolución que la pantalla no puede mostrar y unos ajustes que el hardware no aguanta.

Por eso Hoard clasifica lo que encuentra en una carpeta de partidas:

- **Las partidas** se sincronizan entre máquinas, cada vez que el juego escribe una.
- **Los ficheros de ajustes** (`graphics.ini`, `settings.cfg` y similares) se guardan en cada copia, así que nunca se pierden, pero una restauración no los escribe encima de los de otra máquina. Si la entrada del juego en la base de datos de partidas dice que un `.ini` *es* la partida, se trata como partida.
- **La basura**, como volcados de errores, ficheros temporales, registros del motor tipo `Player.log` y la contabilidad propia de Steam, no se copia, para que abrir un juego sin más no cree una versión nueva.

Cuando sí quieras que los ajustes viajen, marca **Restaurar también los archivos de ajustes** al restaurar una versión, o marca su tipo en **Tipos de archivo**, en la pestaña **Versiones** del juego en los dos PC, para que cada restauración los traiga, también las automáticas. Útil cuando los dos PC tienen la misma pantalla y ya dejaste el juego afinado una vez.

## Sincronizar sin pasar por nuestros servidores

Conviene decirlo explícitamente, porque es la parte que casi todas las comparativas se equivocan. Hay dos formas de usar esto:

- **Hoard One** es la opción gestionada, la que recomendamos a todos: inicias sesión y tus partidas se guardan en nuestros servidores, en la UE.
- **Autoalojarse es tuyo por completo.** Levantas `hoard-server` en tu PC o en tu NAS y tus máquinas sincronizan a través de él. **No hay cuenta con nosotros, ni telemetría hacia nosotros, ni cupo, ni relé**: no pasa nada por nuestros servidores, porque no hay nada nuestro en el camino. Mira [cómo autoalojar Hoard](/guides/self-host-hoard).

El mismo programa, la misma detección. Lo que cambia es de quién es el almacenamiento, y un ajuste por defecto: un servidor autoalojado va podando las versiones antiguas con el tiempo, salvo que lo desactives.

## Consejo

Abre el juego con **Jugar** en Hoard: busca una partida más nueva en tus otros equipos, la baja y solo entonces abre el juego. Si lo abres de otra forma, deja que Hoard termine primero; la **Colección** muestra el estado de cada juego.

<!-- faq -->

## Preguntas frecuentes

### ¿Cuántos PC puedo sincronizar?

Tres en el plan gratuito, ilimitados en Pro, e ilimitados si te autoalojas: tu servidor, tus reglas.

### ¿Tienen que estar las dos máquinas encendidas a la vez?

No. Tu partida sube al servidor cada vez que el juego la escribe y baja cuando la otra máquina la pide, así que el segundo PC puede estar apagado una semana y aun así recibir la última versión al encenderse.

### ¿Y si juego sin conexión?

Sin problema. Hoard apunta lo que cambia mientras juegas sin conexión y sube la última partida él solo en cuanto la máquina vuelve a tener conexión.

### ¿Sincroniza también mods y ajustes?

Las partidas, sí. Los ficheros que son de una máquina concreta — configuración, registros y similares — se suben para que estén en la copia, pero no se escriben encima de la copia de otro PC, porque un ajuste gráfico que le va bien a tu sobremesa rara vez es el que quiere tu portátil.

### ¿Autoalojarse envía algo a Hoard?

No. En modo autoalojado no hay cuenta con nosotros ni telemetría hacia nosotros: tus partidas, tus usuarios y tus registros viven en tu propio servidor y nunca tocan el nuestro.

### ¿Puedo copiar mis ajustes al otro PC de todas formas?

Sí. Marca **Restaurar también los archivos de ajustes** al restaurar una versión, o marca su tipo en **Tipos de archivo**, en los dos PC, para traerlos en cada restauración. Desde la línea de comandos, `hoard restore --allow-ini` hace lo mismo.
