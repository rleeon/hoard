---
title: "Cómo autoalojar Hoard con Docker (self-hosted)"
description: "Monta tu servidor de Hoard con Docker Compose y sincroniza tus partidas entre todos tus equipos: gratis, abierto, sin cuenta con nosotros y sin cupo."
order: 0
featured: true
updated: 2026-12-28
---

Hoard es de código abierto y se puede autoalojar. En lugar de usar Hoard One, puedes ejecutar el mismo `hoard-server` en tu propia máquina y apuntar todos tus dispositivos a él: sin cuenta con nosotros y sin más límite de espacio que el disco que le des. Esta guía deja un servidor funcionando con Docker en pocos minutos.

## Por qué autoalojar Hoard

- **Control total.** Tus partidas viven en hardware que tú controlas, no en la nube de otro.
- **Sin cuota.** El espacio solo lo limita tu propio disco.
- **La misma app, las mismas funciones.** La sincronización en segundo plano y el historial versionado funcionan igual que con Hoard One, con un ajuste por defecto propio: el servidor va podando las versiones antiguas con el tiempo (lo tienes más abajo).
- **Código abierto.** Puedes leer, auditar y modificar el servidor.

Esta es la diferencia clave frente a herramientas manuales como [Ludusavi](/guides/ludusavi-alternative): Ludusavi deja las copias manuales y en local salvo que montes scripts y Rclone por tu cuenta. Hoard te da un servidor dedicado de backup y sincronización que arrancas una vez y al que cada equipo sube y sincroniza automáticamente con historial deduplicado y SHA-256.

## Qué significa autoalojarse para tus datos

Conviene decirlo sin rodeos, porque es lo que casi todas las comparativas se equivocan sobre Hoard.

**Hoard One** es la opción gestionada, la que recomendamos a todos: inicias sesión y tus partidas están en nuestros servidores, en la UE.

**Un Hoard autoalojado es tuyo por completo.** Tus dispositivos hablan con tu servidor y con nada más. **No hay cuenta con nosotros, ni telemetría hacia nosotros, ni cupo, ni relé**: no pasa nada por nuestros servidores, porque no hay nada nuestro en el camino. No podemos ver una partida, ni el nombre de un juego, ni un correo, por la sencilla razón de que nada de eso nos llega. Si Hoard One cerrara mañana, tu montaje seguiría funcionando igual.

Y para ser exactos en una cosa: tu servidor sí tiene sus propios accesos — el usuario que crearás más abajo y un token por dispositivo. Son tuyos, en tu máquina, en tu base de datos. Lo que no existe es una cuenta con nosotros.

## Qué necesitas

- Una máquina que esté siempre encendida (un servidor casero, un NAS que ejecute Docker o un VPS pequeño).
- Docker y Docker Compose instalados (en un NAS Synology, el paquete Container Manager).
- Opcionalmente un dominio y un proxy inverso para HTTPS (recomendado para cualquier cosa fuera de tu red local).

## Instalación con Docker Compose

No hace falta clonar el repositorio. El servidor es una imagen ya compilada (`ghcr.io/rleeon/hoard`, amd64 y arm64), y lo único que descargas es su `docker-compose.yml`:

```sh
mkdir hoard && cd hoard
curl -O https://raw.githubusercontent.com/rleeon/hoard/main/deploy/docker/docker-compose.yml

# Used only on the first start: they create that admin and print a device token in the log, once
HOARD_ADMIN_USERNAME=alice HOARD_ADMIN_PASSWORD='CHANGE_ME' docker compose up -d
docker compose logs -f server                  # wait for "listening", then copy the token
```

En el primer arranque el contenedor escribe un `config.toml` funcional en `./config/`, junto al fichero de compose, así que con `docker compose` a secas no hay nada que preparar. Los datos se guardan en un volumen de Docker (`hoard-data`); haz copia de seguridad como con cualquier otro volumen. El contenedor escucha internamente en el puerto `12421`; usa otro puerto del host con `HOARD_PORT=9000 docker compose up -d`.

Si prefieres leer la configuración antes de arrancar nada, o compilar la imagen tú mismo, la [guía de self-hosting del repositorio](https://github.com/rleeon/hoard/blob/main/SELF-HOST_GUIDE.md) explica cómo clonarlo.

### En un NAS Synology (Container Manager)

Container Manager no tiene línea de comandos donde pasar esas dos variables, y se niega a arrancar un proyecto mientras falte alguna de las carpetas que monta: es el error `Bind mount failed: '…/config' does not exist`. Cuatro pasos resuelven las dos cosas:

1. En File Station, crea una carpeta para Hoard (por ejemplo `docker/hoard`) y, dentro, una carpeta `config` vacía.
2. En Container Manager, abre **Project** → **Create**, elige esa carpeta como ruta, indica que quieres crear un `docker-compose.yml` y pega el contenido del fichero (para verlo, abre en el navegador la URL de la línea `curl` de arriba).
3. En el fichero pegado, sustituye `${HOARD_ADMIN_USERNAME:-}` y `${HOARD_ADMIN_PASSWORD:-}` por el usuario y la contraseña de tu administrador, sin tocar el resto de cada línea, para que queden así:

   ```yaml
   HOARD_ADMIN_USERNAME: alice
   HOARD_ADMIN_PASSWORD: 'CHANGE_ME'
   ```

4. Termina el asistente para arrancarlo y abre el registro de `hoard-server` en **Container**: ahí aparece el token de dispositivo, una sola vez.

Con el fichero tal cual, las partidas se guardan en el almacenamiento propio de Docker, fuera de tus carpetas compartidas. Para tenerlas en una carpeta compartida de la que ya haces copia, crea también una carpeta `data` junto a `config` y cambia la línea `hoard-data:/var/lib/hoard` por `./data:/var/lib/hoard`.

## Crea tu usuario y un token de dispositivo

Si lo arrancaste con `HOARD_ADMIN_USERNAME` y `HOARD_ADMIN_PASSWORD`, esto ya está hecho: el usuario existe y su token está en el log. Si no, créalos por línea de comandos (el servidor no tiene pantalla de registro):

```sh
docker compose exec server hoard-admin --config /etc/hoard/config.toml \
    user create alice --admin --password 'CHANGE_ME'
docker compose exec server hoard-admin --config /etc/hoard/config.toml \
    token create alice --device 'desktop'
```

El token se muestra una sola vez y **no se puede recuperar después**, así que cópialo ahora. Para cada dispositivo que añadas más adelante no hace falta terminal: abre la dirección de tu servidor en el navegador, entra en el panel web con ese usuario y esa contraseña, y usa **Usuarios** → **Nuevo token**.

## Conecta la aplicación de escritorio

Instala la [app de escritorio de Hoard](/download) en cada equipo. En el asistente inicial elige **Self-Host**, y pega la URL de tu servidor y el token que acabas de crear. A partir de ahí se comporta igual que Hoard One: detecta tus juegos, copia las partidas automáticamente y mantiene el historial versionado. Consulta [sincronizar partidas entre varios PC](/guides/sync-game-saves-across-pcs) para el día a día.

## Mantén tu servidor al día

Cómo se actualiza depende de cómo lo instalaste, y equivocarse de comando no da error: simplemente no hace nada. Merece la pena saber cuál es el tuyo.

**Docker Compose.** Baja la imagen nueva y recrea el contenedor. Las dos mitades, en orden:

```sh
docker compose pull
docker compose up -d
```

Si te quedas en la primera, el contenedor viejo sigue corriendo intacto: `/v1/health` sigue informando de la versión antigua y la actualización parece haber fallado en silencio. `git pull` no actualiza ninguna de las dos: lo que corre es la imagen publicada, no tu copia del repositorio. Fija una versión (`ghcr.io/rleeon/hoard:2.0`) en lugar de `:latest` si prefieres elegir tú cuándo llega una nueva.

**Synology (Container Manager).** Hazlo una vez: en el YAML del proyecto, cambia la línea `image:` por estas dos. Es la misma imagen, replicada en Docker Hub, y tus datos se quedan donde están.

```yaml
    image: rleeon/hoard:latest
    pull_policy: always
```

Container Manager sólo muestra *Update available* en imágenes `:latest` de Docker Hub, y por sí solo **Build** reutiliza la imagen que ya tiene en disco, así que borrar el contenedor y reconstruir no cambia nada. Con estas dos líneas, actualizar es **Stop** y luego **Build**.

**Unraid.** Pestaña *Docker* → Hoard → *Apply update* cuando aparezca. No hay nada que teclear.

**Bare metal (systemd).** `sudo hoard-server upgrade` y después `sudo systemctl restart hoard-server`. Cambia el binario de forma atómica y a propósito no reinicia el servicio por su cuenta, para no cortar una sincronización en marcha.

`hoard-server upgrade` es sólo para la instalación bare metal. Dentro de un contenedor se niega a propósito —el cambio de binario no sobreviviría al siguiente `docker compose up -d`— e imprime los dos comandos de arriba; ejecuta `docker compose exec server hoard-server upgrade` si quieres verlo decirlo. Las migraciones de la base de datos las aplica el servidor al arrancar, así que nunca hay un paso aparte para ellas.

## Cuánto historial guarda

Hoard One guarda todas las versiones. Un servidor autoalojado, tal como viene, va podando las antiguas: el historial reciente se queda completo y el antiguo se vuelve más espaciado. Con el ajuste por defecto conserva las 15 versiones más recientes de cada juego y, después, la última de cada una de las 19 horas, los 11 días y las 6 semanas más recientes en las que jugaste. Las versiones más antiguas se eliminan, salvo las que hayas asegurado y la más reciente de cada juego, y una versión eliminada pasa 30 días en la papelera del servidor antes de borrarse del todo.

Para conservarlo todo, pon `snapshot_pruning = false` en la sección `[retention]` de `config.toml` (en `./config/`, junto al fichero de compose) y reinicia el servidor (`docker compose restart` con Docker). En la misma sección, `data_saving` mueve el equilibrio: `0.0` lo conserva casi todo y `1.0` solo lo esencial.

## Llevarlo a producción

Para cualquier cosa expuesta fuera de tu red local, termina el TLS en un proxy inverso (Caddy, nginx o Traefik). Desde la 2.0, los ficheros de más de 64 MB suben por trozos, así que un proxy que limite el tamaño de cada petición ya no los frena. ¿Prefieres bare metal? El repositorio también incluye un script de instalación con `systemd` y un comando `hoard-server upgrade` que cambia el binario de forma atómica sin cortar una sincronización en curso.

## ¿Self-hosted o Hoard One?

Autoalojar es ideal si ya tienes un servidor y quieres control total sin límites. Para todos los demás recomendamos [Hoard One](/pricing): la misma sincronización, gestionada por nosotros, con un plan gratuito para empezar. En cualquier caso, la app y tus partidas siguen siendo portables: puedes cambiar más adelante.

<!-- faq -->

## Preguntas frecuentes

### ¿Un Hoard autoalojado llama a casa?

No. La aplicación de escritorio habla con la dirección de servidor que tú le des. Tus partidas, tus usuarios y tus registros se quedan en tu máquina, y nada de eso nos llega.

### ¿El servidor autoalojado es el mismo código que Hoard One?

Sí, el mismo código de `hoard-server`, bajo AGPL-3.0. La versión alojada añade lo que solo necesita un servicio público, como el registro, los planes y los pagos; todo lo que encuentra, sincroniza y versiona tus partidas es común. No hay una edición comunitaria recortada.

### ¿Dónde se guardan realmente las partidas?

Por defecto, en el volumen de Docker que le des al contenedor, en tu propio disco. Si ya tienes almacenamiento de objetos, el servidor también habla S3, así que MinIO, Garage o Backblaze B2 sirven como respaldo. En cualquier caso, tus dispositivos sólo hablan con tu servidor.

### ¿Puedo montarlo en un NAS?

Sí, en cualquier NAS que ejecute Docker. En Synology, sigue los pasos de Container Manager de arriba; para Unraid, el repositorio incluye una plantilla. En los dos casos la imagen cambia al `PUID`/`PGID` que le indiques, para que las carpetas montadas sean del usuario correcto y no de root.

### ¿Necesito dominio y HTTPS?

En tu propia red local, no. En cuanto el servidor sea accesible desde fuera, pon un proxy inverso delante y termina ahí el TLS: Caddy, nginx o Traefik valen igual.

### ¿Y si mi servidor está caído cuando termino de jugar?

La instantánea se toma en local, así que no se pierde nada. Se sube sola en cuanto el servidor vuelve a responder.

### ¿Puedo empezar en Hoard One y mudarme después?

Sí, y en los dos sentidos. Puedes exportarlo todo desde la página de tu cuenta, y la aplicación se puede apuntar a otro servidor sin reinstalar nada.
