---
title: "Alternativa a SaveSync: sync de partidas gratis y libre"
description: "¿Buscas una alternativa gratis a SaveSync? Hoard copia y sincroniza las partidas de todos tus juegos, no solo de cooperativo, en PC, Linux, macOS y Deck."
order: 29
updated: 2026-12-23
---

SaveSync es una app de pago en Steam, en acceso anticipado, pensada para el cooperativo: mantiene un mundo compartido disponible para el grupo mediante entradas privadas de Steam Workshop, incluso cuando el anfitrión no está conectado. Si lo que quieres es sincronizar gratis tus propias partidas, de todos los juegos a los que juegas y en todas tus máquinas, [Hoard](/download) hace eso, y es de código abierto.

## Qué hace bien SaveSync

- **Mundos de cooperativo.** Pasarle un mundo de Valheim o Factorio a quien hospede esta noche es justo para lo que está hecho.
- **Steam como transporte.** Las partidas viajan como entradas de Workshop privadas, ocultas y cifradas, así que no hay que crear otra cuenta.
- **Se lleva bien con Steam Cloud.** Funciona al lado de la sincronización de Steam en vez de pelearse con ella.

## Dónde se diferencia Hoard

| | SaveSync | Hoard |
|---|---|---|
| Precio | De pago, en Steam | Gratis y de código abierto (AGPL-3.0) |
| Juegos | Un conjunto de juegos de cooperativo compatibles | Todos los juegos de la base de datos comunitaria, 21 emuladores y cualquier carpeta que añadas |
| Almacenamiento | 500 MB incluidos, más a la venta dentro de la app | Hoard One gratis con 2 GB y tres dispositivos, o tu propio servidor sin cupo nuestro |
| Historial | Según la app | Todas las versiones, deduplicadas |
| Plataformas | Windows | Windows, Linux, macOS y SteamOS |
| Compartir un mundo con amigos | Sí | No |

La última fila es la honesta. Si lo que buscas es pasar un mundo entre amigos, SaveSync está hecho para eso y Hoard no. Para todo lo demás, tus propias partidas en el sobremesa, el portátil y la Steam Deck, Hoard cubre más juegos y no cuesta nada.

## Cómo empezar

1. Instala Hoard e inicia sesión en Hoard One, recomendado para todos, o apúntalo a [tu propio servidor](/guides/self-host-hoard).
2. Abre la **Biblioteca**. Tus juegos se detectan desde tus launchers y la base de datos comunitaria de partidas.
3. Juega. Cada partida guardada añade una versión, y con Hoard en tus otras máquinas con la misma cuenta, la más nueva te espera allí. Mira [cómo sincronizar partidas entre Steam Deck y PC](/guides/sync-saves-steam-deck-pc).

¿Prefieres que Hoard copie solo al cerrar el juego, como mucho cada 10 minutos o solo cuando tú se lo pidas? [Elige cuándo copia Hoard](/guides/back-up-game-saves#elige-cuando-copia-hoard).

## Hoard One, o tu propio servidor

Hoard es gratis de las dos maneras, y la aplicación es la misma en ambas:

- **Hoard One**, recomendado para todos. Nada que montar ni que mantener encendido: un servidor gestionado en la UE, gratis con 2 GB y tres dispositivos, sin tarjeta. [Pro](/pricing) solo añade espacio, 100 GB y dispositivos ilimitados, para cuando tus partidas no quepan.
- **Tu propio servidor.** Montas `hoard-server` en un PC, un NAS o una Raspberry Pi y todas tus máquinas sincronizan a través de él. Sin cuenta con nosotros, sin telemetría hacia nosotros y sin cupo nuestro: nada pasa por nuestros servidores, porque no hay nada nuestro en el camino. Mira [cómo montar tu propio servidor de Hoard](/guides/self-host-hoard).

El mismo programa, la misma detección, el mismo historial. Hoard One guarda todas las versiones para siempre; en tu propio servidor decides tú cuánto historial guardar.

## Ten en cuenta que estas herramientas cambian rápido

Las herramientas de sincronización de partidas evolucionan rápido, así que las funciones, emuladores compatibles o límites de esta página pueden quedar desactualizados entre versiones. Consulta las [últimas versiones de Hoard](https://github.com/rleeon/hoard/releases) para ver qué ha cambiado. La forma más fiable de comprobar si Hoard encaja con tu equipo es [probarlo tú mismo](/download): la app, la CLI y el servidor son gratis y de código abierto (AGPL-3.0), Hoard One Free no pide tarjeta y el self-hosting no tiene cuotas.

<!-- faq -->

## Preguntas frecuentes

### ¿Hay una alternativa gratis a SaveSync?

Hoard. La aplicación, la línea de comandos y el servidor son gratis y de código abierto, y Hoard One, el servidor gestionado, es gratis con 2 GB y tres dispositivos. No comparte mundos entre amigos, pero sincroniza tus propias partidas de todos tus juegos.

### ¿Puedo mandarle una partida a un amigo con Hoard?

No como función: Hoard mantiene tus partidas sincronizadas entre tus propias máquinas. Puedes exportar tus partidas tal como las escribió el juego y mandar tú los ficheros.

### ¿Hoard es gratis?

Sí. La aplicación, la línea de comandos y el servidor son gratis y de código abierto (AGPL-3.0), y montar tu propio servidor no cuesta más que la máquina. Hoard One, el servidor gestionado que recomendamos a todos, también es gratis con 2 GB y tres dispositivos; Pro añade espacio por 1,99 € al mes.

### ¿El self-hosting envía algo a Hoard?

No. En tu propio servidor no hay cuenta con nosotros ni telemetría hacia nosotros: tus partidas, tus usuarios y tus logs se quedan en tu máquina y nunca tocan las nuestras.
