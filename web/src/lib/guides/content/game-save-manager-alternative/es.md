---
title: "Alternativa a GameSave Manager: sync automático y Linux"
description: "¿Buscas una alternativa a GameSave Manager? Hoard copia cada partida solo, la sincroniza entre tus PC y una Steam Deck, y funciona en Linux y macOS."
order: 27
updated: 2026-12-23
---

Hay tres programas distintos que se llaman Game Save Manager, y los tres copian partidas en un solo PC con Windows. Si quieres copias que se hagan solas y te sigan a tus otros PC, a una Steam Deck o a Linux, [Hoard](/download) es gratis, de código abierto y está hecho justo para eso.

## Qué Game Save Manager tienes

- **GameSave Manager**, el veterano de código cerrado para Windows. Tiene su propia base de datos de juegos, copia a un único archivo cuando se lo pides o de forma programada, y su **Sync & Link** mueve una carpeta de partidas a Dropbox, OneDrive o Google Drive y deja un enlace en su sitio.
- **Game Save Manager (GSM)**, de dyang886, GPL-3.0, para Windows. Encuentra los juegos instalados con la base de datos de PCGamingWiki, guarda por cada juego una serie de copias locales que rota y se lleva el historial a un PC nuevo en un archivo `.gsmr`.
- **game-save-manager**, de mcthesw, AGPL-3.0, para Windows y popular en comunidades chinas. Copia de forma programada las carpetas que añades, con WebDAV para tener una copia fuera de la máquina.

## Qué hacen bien

- **Sencillos y locales.** Eliges juegos, pulsas copiar y tienes un archivo. Sin cuenta y sin nada que configurar.
- **Buena detección en Windows.** Sus bases de datos grandes encuentran la mayoría de juegos instalados sin que tengas que buscar rutas.
- **Una mudanza limpia a un PC nuevo.** Un solo archivo exportado se lo lleva todo.

Si solo juegas en un PC con Windows y no te importa pulsar un botón, cualquiera de ellos cumple.

## Dónde llega más lejos Hoard

| | Herramientas Game Save Manager | Hoard |
|---|---|---|
| Cuándo copia | Cuando pulsas el botón, o de forma programada | Como tú elijas: en cada guardado, al cerrar, cada cierto tiempo o a mano |
| Sincronización entre PC | Exportar e importar, o una carpeta en la nube con Sync & Link | Automática: la partida más nueva te espera en la siguiente máquina |
| El otro PC puede estar apagado | Solo a través de una carpeta en la nube | Sí, la partida espera en el servidor |
| Historial | Copias locales, o lo que guarde la nube | Todas las versiones, deduplicadas, en todas tus máquinas |
| Partidas a medio escribir | Un cliente de nube puede sincronizar una carpeta enlazada mientras el juego escribe | Nunca sube un fichero a medio escribir ni cambia la partida de un juego abierto |
| Plataformas | Windows | Windows, Linux, macOS y SteamOS |
| Licencia | Código cerrado, GPL-3.0 o AGPL-3.0 | AGPL-3.0, gratis |

¿Prefieres que Hoard copie solo al cerrar el juego, como mucho cada 10 minutos o solo cuando tú se lo pidas? [Elige cuándo copia Hoard](/guides/back-up-game-saves#elige-cuando-copia-hoard).

La fila de Linux es la que busca la gente. Ninguna de las herramientas Game Save Manager funciona en Linux ni en una Steam Deck. Hoard sí, de forma nativa: la misma aplicación en los cuatro sistemas, con los prefijos de Proton y Wine detectados, así que la partida de un juego en tu PC con Windows y la del mismo juego en la Deck quedan como dos versiones de una misma historia.

## Cómo cambiarte

1. Instala [Hoard](/download) e inicia sesión en Hoard One, recomendado para todos, o apúntalo a [tu propio servidor](/guides/self-host-hoard).
2. Si usabas **Sync & Link**, devuelve antes la carpeta de partidas a su sitio original, para que un cliente de nube y Hoard no sincronicen los mismos ficheros.
3. Abre la **Biblioteca**. Hoard encuentra tus juegos con la base de datos comunitaria de partidas y tus launchers; añade a mano cualquier carpeta que se le escape.
4. Juega. La primera versión aparece en el historial en cuanto el juego guarda. Instala Hoard en tus otras máquinas con la misma cuenta y la [sincronización entre PC](/guides/sync-game-saves-across-pcs) ocurre sola.

Tus archivos antiguos de Game Save Manager pueden quedarse donde están como copia en frío.

## Hoard One, o tu propio servidor

Hoard es gratis de las dos maneras, y la aplicación es la misma en ambas:

- **Hoard One**, recomendado para todos. Nada que montar ni que mantener encendido: un servidor gestionado en la UE, gratis con 2 GB y tres dispositivos, sin tarjeta. [Pro](/pricing) solo añade espacio, 100 GB y dispositivos ilimitados, para cuando tus partidas no quepan.
- **Tu propio servidor.** Montas `hoard-server` en un PC, un NAS o una Raspberry Pi y todas tus máquinas sincronizan a través de él. Sin cuenta con nosotros, sin telemetría hacia nosotros y sin cupo nuestro: nada pasa por nuestros servidores, porque no hay nada nuestro en el camino. Mira [cómo montar tu propio servidor de Hoard](/guides/self-host-hoard).

El mismo programa, la misma detección, el mismo historial. Hoard One guarda todas las versiones para siempre; en tu propio servidor decides tú cuánto historial guardar.

## Ten en cuenta que estas herramientas cambian rápido

Las herramientas de sincronización de partidas evolucionan rápido, así que las funciones, emuladores compatibles o límites de esta página pueden quedar desactualizados entre versiones. Consulta las [últimas versiones de Hoard](https://github.com/rleeon/hoard/releases) para ver qué ha cambiado. La forma más fiable de comprobar si Hoard encaja con tu equipo es [probarlo tú mismo](/download): la app, la CLI y el servidor son gratis y de código abierto (AGPL-3.0), Hoard One Free no pide tarjeta y el self-hosting no tiene cuotas.

<!-- faq -->

## Preguntas frecuentes

### ¿Hay un GameSave Manager para Linux?

No: GameSave Manager es solo para Windows, y también los dos Game Save Manager de código abierto. Hoard funciona de forma nativa en Linux y SteamOS, encuentra las partidas dentro de los prefijos de Proton y Wine, y las sincroniza con tus PC con Windows.

### ¿Ludusavi o Game Save Manager?

Los dos son herramientas de copia local manual (Ludusavi es multiplataforma y open source; los Game Save Manager son solo para Windows), así que ninguno te da copias automáticas fuera del equipo ni sincronización sin montajes aparte. **Hoard** supera a ambos de serie: backup automático cada vez que el juego guarda, historial deduplicado verificado con SHA-256 en Windows, Linux, macOS y Steam Deck, más nube EU gratis opcional (**Hoard One**, 2 GB, sin tarjeta) o autoalojamiento sin límites. Lee la [comparativa completa Hoard frente a Ludusavi](/guides/ludusavi-alternative).

### ¿Puedo conservar mis copias antiguas?

Sí. Hoard no las toca. Guarda los archivos como copia en frío; a partir de la primera partida, el historial de Hoard toma el relevo.

### ¿Hoard es gratis?

Sí. La aplicación, la línea de comandos y el servidor son gratis y de código abierto (AGPL-3.0), y montar tu propio servidor no cuesta más que la máquina. Hoard One, el servidor gestionado que recomendamos a todos, también es gratis con 2 GB y tres dispositivos; Pro añade espacio por 1,99 € al mes.

### ¿El self-hosting envía algo a Hoard?

No. En tu propio servidor no hay cuenta con nosotros ni telemetría hacia nosotros: tus partidas, tus usuarios y tus logs se quedan en tu máquina y nunca tocan las nuestras.
