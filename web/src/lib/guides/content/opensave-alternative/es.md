---
title: "Alternativa a OpenSave: entre equipos o con un servidor tuyo"
description: "OpenSave sincroniza de igual a igual; Hoard lo hace a través de un servidor, el nuestro o el tuyo, y guarda cada versión. Cuándo gana cada diseño."
order: 8
updated: 2026-12-23
---

Las dos herramientas resuelven el mismo problema y discrepan en la arquitectura, que es lo único que merece compararse. Esta página pone los dos diseños uno al lado del otro, incluidos los casos en los que el otro es mejor respuesta.

## La diferencia de verdad: entre equipos o con servidor

**OpenSave** es punto a punto. Tus máquinas hablan entre ellas directamente y no hay nada en medio. No hay cuenta ni almacenamiento que pagar, y opcionalmente puede espejar una copia en una nube que ya tengas.

**Hoard** sincroniza a través de un servidor. Ese servidor es Hoard One, gestionado por nosotros, o `hoard-server` corriendo en tu propio PC o NAS. Tu partida sube cada vez que el juego la escribe, y baja cuando otra máquina la pide. ¿Prefieres que Hoard copie solo al cerrar el juego, como mucho cada 10 minutos o solo cuando tú se lo pidas? [Elige cuándo copia Hoard](/guides/back-up-game-saves#elige-cuando-copia-hoard).

Todo lo demás sale de esa única decisión.

## Qué te da tener un servidor

- **La otra máquina no tiene que estar encendida.** Terminas en el sobremesa, el portátil sigue cerrado una semana, y la última partida está esperando cuando lo abres. Lo punto a punto necesita los dos extremos despiertos a la vez, que es perfecto en un escritorio e incómodo con una consola de mano que coges dos veces al mes.
- **Un historial de versiones, no sólo el último estado.** Cada partida guardada es una versión a la que puedes volver. Es la parte que importa el día que un mod se come tu mundo o una partida se escribe a medias: una sincronización directa copia fielmente el fichero roto al otro PC.
- **Una copia que sobrevive al hardware.** Que tus dos PC mueran en el mismo piso no es un escenario exótico. Una partida que sólo existió en esas dos máquinas se muere con ellas.
- **Nada que preparar en la red.** Ningún NAT que atravesar, ningún puerto que abrir, ninguna condición de estar los dos en la misma LAN.

## Qué te da lo punto a punto

Siendo justos con el otro lado:

- **Ningún almacenamiento que pagar, nunca.** No hay cupo que agotar porque no hay depósito. El plan gratuito de Hoard One son 2 GB, y por encima pagas o te autoalojas.
- **Nada en medio por diseño.** Si el objetivo es que un fichero no toque nunca el disco de un tercero, la transferencia directa es la respuesta más corta posible.
- **Nada que mantener.** Ningún servidor en pie, ni siquiera el tuyo.

Si juegas en dos sobremesas que están los dos encendidos, nunca quieres volver atrás y prefieres no pensar en almacenamiento, ese diseño encaja limpio y Hoard es más maquinaria de la que necesitas.

## La cuestión de la privacidad, con precisión

Aquí es donde las comparativas de Hoard suelen equivocarse, así que conviene ser exacto. Hay dos formas de usar Hoard, y son genuinamente distintas:

- **Hoard One** es la opción gestionada, la que recomendamos a todos: inicias sesión y tus partidas se guardan en nuestros servidores, en la UE.
- **Autoalojarse es tuyo por completo.** Levantas `hoard-server` en tu PC o en tu NAS y tus partidas van de tu máquina a tu disco. **No hay cuenta con nosotros, ni telemetría hacia nosotros, ni cupo, ni relé**: no pasa nada por nuestros servidores, porque no hay nada nuestro en el camino. No podemos ver una partida, ni el nombre de un juego, ni un correo, porque nada de eso nos llega. Si Hoard One cerrara mañana, un montaje autoalojado seguiría igual.

O sea que «servidor» no significa «el ordenador de otro» salvo que tú lo elijas. Un Hoard autoalojado mantiene tus partidas en hardware tuyo, exactamente igual que una transferencia directa, y encima te da el historial y el caso de la máquina apagada.

## Detección y cobertura

Las dos herramientas encuentran partidas de un catálogo grande de forma automática. Hoard lee el mismo manifiesto comunitario de ubicaciones que comparte el ecosistema open source, con más de 20.000 títulos, y le suma el barrido de bibliotecas de Steam, los procesos en ejecución y un escaneo del disco. En los juegos de Steam rastrea `<AppID>/remote/` dentro de `userdata` y no la carpeta de encima, porque la padre guarda `remotecache.vdf` y ficheros de logros y tiempo jugado propios de cada máquina: si sincronizas eso, cada arranque parece un conflicto. Lo raro se lo señalas a mano.

## ¿Cuál deberías usar?

- **Punto a punto** si tus máquinas están encendidas a la vez, no quieres almacenamiento en la ecuación y la última partida es todo lo que has necesitado nunca.
- **Hoard** si quieres un historial al que volver, una máquina que pueda estar apagada una semana y una copia que sobreviva a los dos PC, con la opción de usar nuestra nube o tu propio servidor.

Hay una [comparativa de todas las herramientas de sincronización](/guides/game-save-sync-comparison) si quieres el panorama completo, y una [comparativa con Ludusavi](/guides/ludusavi-alternative) para la parte de copias locales.

## Ten en cuenta que estas herramientas cambian rápido

Las herramientas de sincronización de partidas evolucionan rápido, así que las funciones, emuladores compatibles o límites de esta página pueden quedar desactualizados entre versiones. Consulta las [últimas versiones de Hoard](https://github.com/rleeon/hoard/releases) para ver qué ha cambiado. La forma más fiable de comprobar si Hoard encaja con tu equipo es [probarlo tú mismo](/download): la app, la CLI y el servidor son gratis y de código abierto (AGPL-3.0), Hoard One Free no pide tarjeta y el self-hosting no tiene cuotas.

<!-- faq -->

## Preguntas frecuentes

### ¿Hoard necesita cuenta?

Para Hoard One sí, porque es a lo que está atada la sincronización. Autoalojado no hay ninguna cuenta con nosotros: tu servidor tiene sus propios usuarios y un token por dispositivo, y no salen de tu máquina.

### ¿Puede funcionar Hoard sin ninguna nube?

Sí. Levanta `hoard-server` en un PC o en un NAS y tus partidas van de tu máquina a tu disco, sin que nada pase por nuestros servidores.

### ¿Tienen que estar los dos PC encendidos a la vez?

No, y ésa es la ventaja práctica de sincronizar a través de un servidor. Tu partida sube cada vez que el juego la escribe y baja cuando la otra máquina la pida.

### ¿Una transferencia directa guarda historial de versiones?

No de por sí: copiar un fichero a otra máquina te deja el estado actual en las dos. Hoard guarda cada partida como una versión, y eso es lo que hace posible volver atrás desde una partida corrupta.

### ¿Hoard también es open source?

Sí, AGPL-3.0, servidor incluido. El servidor autoalojado sale del mismo código que usamos nosotros, no de una edición recortada.
