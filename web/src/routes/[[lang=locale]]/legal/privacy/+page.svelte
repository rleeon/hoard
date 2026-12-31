<script lang="ts">
  import { _, locale } from 'svelte-i18n';
  import Seo from '$lib/components/Seo.svelte';
  import { localeHref } from '$lib/i18n/href';
  import { ArrowLeft } from 'lucide-svelte';

  const isEs = $derived(String($locale ?? 'en').toLowerCase().startsWith('es'));
  // The binding legal text exists in ES and EN. Other locales render the EN
  // text with a courtesy notice; the Spanish version prevails.
  const courtesy = $derived(!['en', 'es'].includes(String($locale ?? 'en').slice(0, 2)));
</script>

<Seo path="/legal/privacy" key="privacy" />

<section class="mx-auto max-w-3xl px-4 pb-16 pt-16 sm:px-6 sm:pb-20 sm:pt-20 2xl:pt-12">
  <a
    href={$localeHref('/')}
    class="ring-focus inline-flex items-center gap-1.5 text-sm text-ink-soft transition-colors hover:text-ink"
  >
    <ArrowLeft class="h-4 w-4" />
    {$_('legal.back_home')}
  </a>

  <h1 class="mt-6 text-balance text-4xl font-semibold tracking-tight text-ink sm:text-5xl">
    {$_('legal.privacy_title')}
  </h1>
  <p class="mt-3 text-sm text-ink-faint">{$_('legal.privacy_last_updated')}</p>

  {#if courtesy}
    <p class="mt-5 rounded-lg border border-amber-500/40 bg-amber-500/10 px-4 py-3 text-sm text-amber-300">
      {$_('legal.courtesy_notice')}
    </p>
  {/if}

  <article
    class="prose-legal mt-10 space-y-6 text-[15px] leading-relaxed text-ink-soft [&_h2]:mt-10 [&_h2]:text-xl [&_h2]:font-semibold [&_h2]:text-ink [&_h3]:mt-6 [&_h3]:text-base [&_h3]:font-semibold [&_h3]:text-ink [&_a]:text-accent [&_a]:underline [&_a:hover]:text-emerald-300 [&_strong]:text-ink [&_ul]:list-disc [&_ul]:pl-6 [&_ul]:space-y-1.5 [&_li]:marker:text-ink-faint [&_table]:w-full [&_table]:text-sm [&_th]:text-left [&_th]:font-semibold [&_th]:text-ink [&_th]:py-2 [&_th]:pr-4 [&_td]:py-2 [&_td]:pr-4 [&_td]:text-ink-soft [&_tr]:border-t [&_tr]:border-line"
  >
    {#if isEs}
      <p>
        Esta Política explica qué datos personales tratamos cuando usas Hoard, para qué, con
        quién los compartimos, cuánto los guardamos y qué derechos tienes. El responsable del
        tratamiento es <strong>Raimundo León Oliva</strong>, persona física residente en
        España, con los datos de identificación completos publicados en el
        <a href={$localeHref('/legal/notice')}>Aviso Legal</a> y contacto en
        <a href="mailto:support@hoard.services">support@hoard.services</a>. No estamos obligados
        a designar Delegado de Protección de Datos; las consultas se atienden en esa misma
        dirección.
      </p>
      <p>
        Esta Política se aplica al <strong>servicio gestionado</strong> en hoard.services. Si
        auto-alojas Hoard en tu propio servidor, el responsable del tratamiento eres tú y
        nosotros no recibimos ninguno de esos datos.
      </p>

      <h2>1. Qué datos tratamos</h2>
      <h3>1.1. Datos de cuenta</h3>
      <p>
        Tu dirección de correo electrónico, un identificador único de cuenta y la fecha de
        registro. Si inicias sesión con Google, Discord, GitHub o Twitch, también el
        identificador que ese proveedor da a tu cuenta y, cuando lo comparte, el nombre y la
        foto de perfil que tengas allí, que sólo usamos para mostrar tu cuenta en la aplicación.
        No te pedimos tu nombre real. El proveedor que elijas trata tus datos como responsable
        independiente, según su propia política de privacidad.
      </p>
      <p>
        Por cada dispositivo en el que inicias sesión guardamos su nombre, su sistema operativo,
        la versión de la aplicación, cuándo se conectó por última vez y el identificador de su
        sesión. Sirven para enseñarte tus dispositivos, avisarte cuando entra uno nuevo y cerrar
        la sesión de uno cuando lo desvinculas.
      </p>

      <h3>1.2. Tu contenido y sus metadatos</h3>
      <p>
        Las instantáneas de partidas que subes, los nombres y slugs de los juegos, las
        etiquetas que les pongas, y por cada versión: tamaño, hash SHA-256, marca de tiempo y
        el <strong>nombre y el identificador del dispositivo</strong> desde el que se creó, para
        que el historial pueda decirte de qué equipo salió cada copia.
      </p>
      <p>
        También guardamos <strong>en qué carpeta tiene cada partida cada uno de tus
        dispositivos</strong>, y qué versión tiene, para enseñártelo en los demás. Tu carpeta
        personal, donde aparece tu nombre de usuario, se sustituye por «~» antes de salir de tu
        equipo.
      </p>
      <p>
        También guardamos <strong>el nombre, la carátula y el fondo que eliges para cada
        juego</strong>, para enseñártelos en tus demás dispositivos. De las imágenes guardamos
        sólo su enlace en la tienda o el catálogo de donde salen, nunca la imagen. De un
        juego de móvil guardamos también qué aplicación es, para que los demás sepan cuál
        buscar.
      </p>

      <h3>1.3. Tiempo de juego</h3>
      <p>
        Si usas las funciones de estadísticas, la aplicación registra <strong>segundos jugados
        por juego y día local</strong>, por dispositivo, y los sincroniza con tu cuenta para que
        el historial sobreviva a un cambio de equipo y para generar tu resumen anual. Es un dato
        de tu actividad: puedes desactivar la sincronización o borrarlo eliminando la cuenta.
      </p>

      <h3>1.4. Diagnóstico y telemetría de producto (desactivable)</h3>
      <p>
        Si mantienes activada la opción <strong>"Enviar diagnóstico"</strong> de
        los ajustes de la aplicación —viene <strong>activada por defecto</strong> y puedes
        apagarla en cualquier momento, con efecto inmediato— la aplicación nos envía:
      </p>
      <ul>
        <li>
          <strong>Eventos de diagnóstico</strong> de nivel informativo o superior (nunca de
          depuración), con el nombre de tu dispositivo y un identificador estable generado por
          la app, para diagnosticar fallos de sincronización.
        </li>
        <li>
          <strong>Correcciones de detección</strong>: cuándo la detección automática se
          equivocó y qué hiciste para arreglarlo (el veredicto, el juego y la
          <em>forma</em> de la ruta, con los segmentos personales sustituidos antes de salir de
          tu equipo). Es lo que nos permite mejorar la detección sin depender de que la gente
          escriba por Discord.
        </li>
        <li>
          <strong>Uso de la aplicación</strong> (sólo con Hoard One): el día en que abres la
          aplicación, cuándo restauras una copia a mano, qué pantallas del plan Pro abres y desde
          dónde, y si el pago llegó a abrirse. Nunca se envía a un servidor propio.
        </li>
        <li>
          <strong>Decisiones de las IAs</strong> (sólo con Hoard One, mientras las afinamos): qué
          carpetas, programas abiertos y archivos miraron los tres modelos que funcionan en tu
          equipo, y qué decidió cada uno, con la ruta y la lista de lo que hay en la carpeta
          (nombres, tamaños y fechas). También qué programa elegiste a mano para abrir un juego
          y qué opinaban de él. Sirve para corregirlos y entrenarlos. Nunca enviamos el
          contenido de tus archivos. Tu nombre de usuario, tu identificador de Steam y los
          correos se tapan antes de salir de tu equipo. Se borra a los 90 días.
        </li>
      </ul>
      <p>
        Si desactivas la opción, no se envía nada de lo anterior y el Servicio sigue funcionando
        igual.
      </p>
      <p>
        Aparte, y sin depender de esa opción porque nacen del propio funcionamiento del Servicio,
        el servidor de Hoard One anota los <strong>hitos de tu cuenta</strong>: el alta, la
        primera copia subida y la primera descargada, cada dispositivo nuevo, cuándo el espacio
        usado cruza el 50, el 80 y el 100 %, los rechazos por falta de espacio o por tamaño, las
        limpiezas automáticas, las solicitudes de pago y los cambios de tu suscripción, las
        exportaciones, el borrado o la reactivación de la cuenta y, una vez al día, que tu equipo
        se conectó. Los usamos, sobre todo en conjunto, para entender cómo se usa el Servicio y
        qué hace que alguien pase al plan Pro.
      </p>

      <h3>1.5. Datos técnicos</h3>
      <p>
        Dirección IP, agente de usuario y versión de la aplicación cuando contactas con la API,
        registrados para diagnóstico, seguridad y prevención de abuso.
      </p>

      <h3>1.6. Datos de facturación</h3>
      <p>
        Los trata íntegramente nuestro Comerciante Registrado, Polar Software Inc. Nosotros sólo
        recibimos el estado de la suscripción (plan, periodo, próxima renovación, cancelación) y
        un identificador de cliente. <strong>No vemos ni almacenamos tu tarjeta, tu nombre
        fiscal ni tu dirección postal.</strong>
      </p>

      <h3>1.7. Avisos de servicio por correo</h3>
      <p>
        Te escribimos cuando algo afecta a tus partidas y no está a la vista en la aplicación:
        cuando la limpieza automática borra versiones antiguas para hacer sitio, cuando una copia
        no cabe en tu espacio, cuando un juego supera el tamaño máximo por juego, cuando un juego
        archivado está a punto de borrarse, cuando tu cuenta usa todos sus dispositivos, cuando
        un dispositivo nuevo inicia sesión en tu cuenta, y cuando está lista una exportación que
        has pedido. Las cuentas Pro sólo reciben el de dispositivo nuevo y el de la exportación.
      </p>
      <p>
        Para no repetirte el mismo aviso guardamos qué aviso te mandamos y cuándo. El de la
        limpieza automática se repite como mucho una vez al día mientras dure, y lleva un enlace
        para dejar de recibirlo; ese enlace no identifica tu cuenta y deja de tener efecto a las
        dos semanas sin limpiezas. El de dispositivo nuevo sale como mucho una vez al día por
        dispositivo y también lleva un enlace para no recibirlo más; ese no caduca.
      </p>
      <p>
        Algunos de esos avisos incluyen una oferta para pasarte a Pro. Puedes rechazarlas al
        registrarte o en cualquier momento desde el enlace que va al pie de cada uno: dejan de
        llegarte las ofertas y sigues recibiendo los avisos sobre tus partidas. Nunca te mandamos
        correos que sólo sean publicidad.
      </p>

      <h2>2. Para qué los usamos y con qué base legal</h2>
      <table>
        <thead>
          <tr><th>Finalidad</th><th>Base legal</th></tr>
        </thead>
        <tbody>
          <tr><td>Crear y gestionar tu cuenta, autenticarte</td><td>Ejecución del contrato (art. 6.1.b RGPD)</td></tr>
          <tr><td>Almacenar, versionar y sincronizar tus partidas</td><td>Ejecución del contrato</td></tr>
          <tr><td>Registrar tu tiempo de juego y generar tu resumen</td><td>Ejecución del contrato</td></tr>
          <tr><td>Gestionar tu suscripción y aplicar los límites del plan</td><td>Ejecución del contrato</td></tr>
          <tr><td>Guardar la fecha y versión de los términos que aceptaste</td><td>Obligación legal e interés legítimo (prueba del consentimiento contractual)</td></tr>
          <tr><td>Seguridad de tu cuenta (aviso de dispositivo nuevo, cierre de sesión al desvincular un dispositivo), prevención de abuso y captcha en el inicio de sesión</td><td>Interés legítimo (art. 6.1.f)</td></tr>
          <tr><td>Diagnóstico y telemetría de producto</td><td>Interés legítimo, con interruptor de desactivación (apartado 1.4)</td></tr>
          <tr><td>Comunicaciones de servicio y avisos críticos</td><td>Ejecución del contrato</td></tr>
          <tr><td>Ofertas de Pro dentro de los avisos de servicio</td><td>Interés legítimo y art. 21.2 LSSI (cliente, servicio propio similar), con rechazo en cada mensaje</td></tr>
          <tr><td>Obligaciones fiscales y requerimientos de autoridades</td><td>Obligación legal (art. 6.1.c)</td></tr>
        </tbody>
      </table>
      <p>
        Puedes oponerte en cualquier momento a los tratamientos basados en interés legítimo. En
        el caso de la telemetría, la oposición es inmediata y la ejerces tú mismo desde los
        ajustes de la aplicación.
      </p>

      <h2>3. Sub-encargados del tratamiento</h2>
      <p>
        Para operar el Servicio recurrimos a los proveedores listados en la página de
        <a href={$localeHref('/legal/subprocessors')}>sub-encargados</a>, que mantenemos
        actualizada y en la que anunciamos las altas y bajas con antelación. Todos están sujetos
        a un contrato de encargo del tratamiento conforme al art. 28 del RGPD.
      </p>
      <table>
        <thead>
          <tr><th>Proveedor</th><th>Función</th><th>Datos alojados en</th></tr>
        </thead>
        <tbody>
          <tr><td>Supabase (Supabase Pte Ltd, sobre AWS)</td><td>Autenticación</td><td>Fráncfort, Alemania</td></tr>
          <tr><td>Hetzner (Hetzner Online GmbH)</td><td>Alojamiento de la API, de la base de datos y de las partidas</td><td>Falkenstein, Alemania</td></tr>
          <tr><td>Cloudflare (Cloudflare, Inc.)</td><td>Proxy y protección de la API</td><td>Red global de Cloudflare</td></tr>
          <tr><td>Cloudflare Turnstile (Cloudflare, Inc.)</td><td>Captcha del inicio de sesión web</td><td>Red global de Cloudflare</td></tr>
          <tr><td>GitHub Pages (Microsoft Corp.)</td><td>Alojamiento del sitio público</td><td>Red CDN</td></tr>
          <tr><td>Polar Software Inc.</td><td>Comerciante Registrado: cobro, IVA, facturación</td><td>Estados Unidos</td></tr>
          <tr><td>Resend (Resend, Inc.)</td><td>Correo transaccional</td><td>Unión Europea</td></tr>
        </tbody>
      </table>

      <h2>4. Ubicación y transferencias internacionales</h2>
      <p>
        Tu cuenta, tus metadatos, tu tiempo de juego y tus instantáneas
        <strong>se almacenan en la Unión Europea</strong>: la base de datos y los archivos, en
        servidores de Hetzner en Falkenstein, Alemania. La autenticación se sirve desde
        Fráncfort. No replicamos ese contenido fuera de la UE.
      </p>
      <p>
        Hay tratamientos accesorios que sí implican a proveedores establecidos en Estados
        Unidos: el <strong>captcha</strong> del inicio de sesión web (Cloudflare Turnstile ve tu
        dirección IP y señales de tu navegador), el <strong>proxy de la API</strong> (las
        peticiones de la aplicación pasan por la red de Cloudflare, que ve tu dirección IP y ese
        tráfico), la <strong>entrega del sitio público</strong>
        por CDN, y la <strong>facturación</strong> a través de Polar, que trata tus datos de
        pago como responsable independiente conforme a su propia política. Estas transferencias
        se amparan en el marco EU-U.S. Data Privacy Framework y, subsidiariamente, en cláusulas
        contractuales tipo aprobadas por la Comisión Europea.
      </p>

      <h2>5. Cuánto tiempo los guardamos</h2>
      <table>
        <thead>
          <tr><th>Dato</th><th>Plazo</th></tr>
        </thead>
        <tbody>
          <tr><td>Cuenta, instantáneas, metadatos y tiempo de juego</td><td>Mientras la cuenta esté activa. Una cuenta gratuita que pasa 3 meses sin usarse se borra entera, con aviso por email un mes antes</td></tr>
          <tr><td>Dispositivos y sus sesiones</td><td>Mientras la cuenta esté activa; un dispositivo que lleva 90 días sin conectarse se borra solo, y la sesión de uno desvinculado se olvida 7 días después de cerrarse</td></tr>
          <tr><td>Cuenta eliminada por ti</td><td>30 días de gracia reversibles, después borrado permanente</td></tr>
          <tr><td>Versiones que borras tú o que borra la limpieza por espacio</td><td>Al momento y sin recuperación; sus ficheros desaparecen del almacenamiento en unas horas</td></tr>
          <tr><td>Juegos que archivas</td><td>7 días recuperables, después purga definitiva</td></tr>
          <tr><td>Logs técnicos de la API (IP, agente de usuario)</td><td>Hasta 30 días</td></tr>
          <tr><td>Eventos de diagnóstico de la aplicación</td><td>14 días</td></tr>
          <tr><td>Telemetría de producto (detección y uso de Screen)</td><td>180 días</td></tr>
          <tr><td>Decisiones de las IAs</td><td>90 días</td></tr>
          <tr><td>En qué carpeta tiene cada partida cada dispositivo</td><td>Hasta que desvinculas el dispositivo o eliminas la partida</td></tr>
          <tr><td>Uso de la aplicación e hitos de la cuenta</td><td>2 años, o hasta que borres la cuenta</td></tr>
          <tr><td>Registro de avisos enviados por correo</td><td>Hasta que se resuelve lo que los motivó; el de la limpieza automática, 14 días después del último; el de dispositivo nuevo, un día, y tu decisión de no recibirlo, mientras exista la cuenta</td></tr>
          <tr><td>Fecha en que rechazaste las ofertas</td><td>Mientras exista la cuenta</td></tr>
          <tr><td>Registro de aceptación de los términos</td><td>Mientras dure la relación y 5 años más</td></tr>
          <tr><td>Facturación</td><td>Conservada por el Comerciante Registrado durante los plazos fiscales aplicables</td></tr>
        </tbody>
      </table>

      <h2>6. Decisiones automatizadas</h2>
      <p>
        No tomamos decisiones automatizadas con efectos jurídicos sobre ti ni te aplicamos
        elaboración de perfiles. Sí opera un proceso automático que conviene que conozcas: la
        <strong>limpieza de espacio</strong>, que elimina versiones antiguas cuando tu uso cruza
        un umbral de tu cuota, respetando siempre la versión más reciente, las que hayas fijado
        y un mínimo por juego. Está descrita en el apartado 9 de los
        <a href={$localeHref('/legal/terms')}>Términos</a>.
      </p>

      <h2>7. Tus derechos</h2>
      <p>
        Tienes derecho a acceder a tus datos, rectificarlos, suprimirlos, limitar u oponerte a
        su tratamiento, y a recibirlos en formato portable. Muchos de estos derechos están
        automatizados en el producto:
      </p>
      <ul>
        <li><strong>Acceso y portabilidad</strong>: puedes lanzar una exportación completa de tus datos desde tu cuenta y descargarla cuando esté lista.</li>
        <li><strong>Supresión</strong>: puedes eliminar la cuenta entera desde la sección Cuenta, con 30 días para arrepentirte.</li>
        <li><strong>Oposición a la telemetría</strong>: un interruptor en los ajustes de la aplicación.</li>
      </ul>
      <p>
        Para cualquier otro derecho, escríbenos a
        <a href="mailto:support@hoard.services">support@hoard.services</a>. Responderemos en el
        plazo máximo de un mes. Si consideras que hemos tratado tus datos indebidamente, puedes
        reclamar ante la Agencia Española de Protección de Datos en
        <a href="https://www.aepd.es" target="_blank" rel="noopener">aepd.es</a> o ante la
        autoridad de control de tu país de residencia.
      </p>

      <h2>8. Cookies y almacenamiento en tu navegador</h2>
      <p>
        El sitio público <strong>no usa cookies de seguimiento, publicidad ni analítica de
        terceros</strong>, y no comparte datos con redes sociales. Sólo usamos:
      </p>
      <ul>
        <li>almacenamiento local del navegador (localStorage) para mantener tu sesión iniciada;</li>
        <li>almacenamiento local para recordar tu idioma;</li>
        <li>en la página de inicio de sesión, el widget captcha de Cloudflare Turnstile, que puede almacenar un identificador temporal en tu navegador con la única finalidad de distinguirte de un bot.</li>
      </ul>
      <p>
        Todo ello es técnicamente necesario para prestar el servicio que solicitas, por lo que
        no requiere tu consentimiento previo conforme al art. 22.2 de la LSSI.
      </p>

      <h2>9. Menores</h2>
      <p>
        El Servicio no está dirigido a menores de 16 años, o de la edad mínima de consentimiento
        digital aplicable en tu país si es superior. No recogemos deliberadamente datos de
        menores de esa edad; si detectas una cuenta así, escríbenos y la eliminaremos.
      </p>

      <h2>10. Seguridad e incidentes</h2>
      <p>
        Toda la comunicación entre la aplicación y el servidor viaja por TLS, y las copias de
        seguridad de la base de datos se guardan cifradas. El contenido de tus partidas no se
        cifra en el almacenamiento. No almacenamos contraseñas en claro: la
        autenticación está delegada en Supabase, que aplica funciones de hash robustas. Te
        avisamos por correo cuando un dispositivo nuevo inicia sesión en tu cuenta, y al
        desvincular uno su sesión se cierra y deja de poder sincronizar. El
        acceso a la API queda registrado y las credenciales del servicio se guardan en el
        llavero del sistema operativo. Aplicamos el principio de mínimo privilegio en el acceso
        a producción.
      </p>
      <p>
        Si se produjera una violación de seguridad que suponga un riesgo para tus derechos, la
        notificaremos a la AEPD en un plazo de <strong>72 horas</strong> desde que tengamos
        constancia, y te informaremos a ti sin dilación indebida cuando el riesgo sea alto.
        Ninguna medida es infalible: te recomendamos no usar el Servicio para datos legalmente
        sensibles.
      </p>

      <h2>11. Cambios en esta Política</h2>
      <p>
        Podemos actualizar esta Política. Los cambios sustanciales se notificarán por correo
        electrónico y dentro de la aplicación con al menos 30 días de antelación. La fecha de
        última actualización del encabezado indica siempre la versión vigente.
      </p>

      <h2>12. Contacto</h2>
      <p>
        Para cualquier cuestión de privacidad o para ejercer tus derechos:
        <a href="mailto:support@hoard.services">support@hoard.services</a>.
      </p>
    {:else}
      <p>
        This Policy explains what personal data we process when you use Hoard, why, who we share
        it with, how long we keep it and what rights you have. The data controller is
        <strong>Raimundo León Oliva</strong>, a natural person resident in Spain, whose full
        identification details are published in the
        <a href={$localeHref('/legal/notice')}>Legal Notice</a>, contactable at
        <a href="mailto:support@hoard.services">support@hoard.services</a>. We are not required
        to appoint a Data Protection Officer; enquiries are handled at that same address.
      </p>
      <p>
        This Policy applies to the <strong>managed service</strong> at hoard.services. If you
        self-host Hoard on your own server, you are the controller and none of that data reaches
        us.
      </p>

      <h2>1. What data we process</h2>
      <h3>1.1. Account data</h3>
      <p>
        Your email address, a unique account identifier and the sign-up date. If you sign in
        with Google, Discord, GitHub or Twitch, also the identifier that provider gives
        your account and, when it shares them, the name and profile picture you have there, which
        we only use to show your account in the app. We never ask for your real name. The
        provider you choose processes your data as an independent controller, under its own
        privacy policy.
      </p>
      <p>
        For each device you sign in on we keep its name, its operating system, the app version,
        when it last connected and the identifier of its session. They are there to show you your
        devices, tell you when a new one signs in, and sign one out when you unlink it.
      </p>

      <h3>1.2. Your content and its metadata</h3>
      <p>
        The save snapshots you upload, game names and slugs, any labels you add, and per
        version: size, SHA-256 hash, timestamp and the
        <strong>name and identifier of the device</strong> it was created on, so your history
        can tell you which machine each copy came from.
      </p>
      <p>
        We also keep <strong>which folder each of your devices has each save in</strong>, and
        which version it has, to show it on the others. Your home folder, where your username
        appears, is replaced with “~” before it leaves your machine.
      </p>
      <p>
        We also keep <strong>the name, the cover and the background you pick for each
        game</strong>, to show them on your other devices. Of the pictures we only keep their
        link in the store or catalogue they come from, never the picture itself. Of a
        phone&rsquo;s game we also keep which app it is, so that the others know which one to
        look for.
      </p>

      <h3>1.3. Playtime</h3>
      <p>
        If you use the statistics features, the application records
        <strong>seconds played per game and local day</strong>, per device, and syncs them with
        your account so the history survives a machine change and your yearly recap can be
        built. It is activity data: you can stop syncing it or erase it by deleting your
        account.
      </p>

      <h3>1.4. Diagnostics and product telemetry (switchable)</h3>
      <p>
        If you keep the <strong>"Send diagnostics"</strong> setting on — it is
        <strong>on by default</strong> and you can turn it off at any time, with immediate
        effect — the application sends us:
      </p>
      <ul>
        <li>
          <strong>Diagnostic events</strong> at info level or above (never debug), carrying your
          device name and a stable identifier generated by the app, to diagnose sync failures.
        </li>
        <li>
          <strong>Detection corrections</strong>: when automatic detection got it wrong and what
          you did to fix it (the verdict, the game and the <em>shape</em> of the path, with
          personal segments replaced before leaving your machine). This is what lets us improve
          detection without relying on people writing in on Discord.
        </li>
        <li>
          <strong>App usage</strong> (Hoard One only): the day you open the application, when
          you restore a copy by hand, which Pro plan screens you open and from where, and whether
          the payment page was reached. It is never sent to a server of your own.
        </li>
        <li>
          <strong>AI decisions</strong> (Hoard One only, while we tune them): which folders, open
          programs and files the three models that run on your machine looked at, and what each
          one decided, with the path and a list of what is in the folder (names, sizes and
          dates). Also which program you picked by hand to open a game, and what they made of it.
          It is used to correct and train them. We never send the contents of your files.
          Your username, your Steam ID and any email addresses are masked before leaving your
          machine. Deleted after 90 days.
        </li>
      </ul>
      <p>
        With the setting off, none of the above is sent and the Service works exactly the same.
      </p>
      <p>
        Separately, and regardless of that setting because they arise from the Service's own
        operation, the Hoard One server records your <strong>account milestones</strong>:
        sign-up, the first copy uploaded and the first one downloaded, each new device, when the
        space used crosses 50, 80 and 100 %, refusals for lack of space or for size, automatic
        cleanups, payment requests and changes to your subscription, exports, account deletion or
        reactivation and, once a day, that your device checked in. We use them, mostly in
        aggregate, to understand how the Service is used and what leads someone to the Pro plan.
      </p>

      <h3>1.5. Technical data</h3>
      <p>
        IP address, user agent and application version when you contact the API, logged for
        diagnostics, security and abuse prevention.
      </p>

      <h3>1.6. Billing data</h3>
      <p>
        Handled entirely by our Merchant of Record, Polar Software Inc. We only receive
        subscription status (plan, period, next renewal, cancellation) and a customer
        identifier. <strong>We never see or store your card, tax name or postal address.</strong>
      </p>

      <h3>1.7. Service notices by email</h3>
      <p>
        We write to you when something affects your saves and is not in front of you in the app:
        when automatic cleanup deletes old versions to make room, when a backup does not fit in
        your space, when a game goes over the per-game size limit, when an archived game is about
        to be deleted, when your account is using all its devices, when a new device signs in to
        your account, and when an export you asked for is ready. Pro accounts only receive the new
        device one and the export one.
      </p>
      <p>
        So as not to repeat ourselves we keep a record of which notice we sent you and when. The
        cleanup notice repeats at most once a day while it lasts and carries a link to stop it;
        that link does not identify your account, and it lapses after two weeks without a
        cleanup. The new device notice goes out at most once a day per device and also carries a
        link to stop it for good; that one does not lapse.
      </p>
      <p>
        Some of those notices include an offer to move to Pro. You can refuse them when you sign up
        or at any time from the link at the foot of each one: the offers stop and the notices about
        your saves keep coming. We never send email that is only advertising.
      </p>

      <h2>2. Purposes and legal bases</h2>
      <table>
        <thead>
          <tr><th>Purpose</th><th>Legal basis</th></tr>
        </thead>
        <tbody>
          <tr><td>Creating and managing your account, authenticating you</td><td>Performance of contract (art. 6(1)(b) GDPR)</td></tr>
          <tr><td>Storing, versioning and syncing your saves</td><td>Performance of contract</td></tr>
          <tr><td>Recording your playtime and building your recap</td><td>Performance of contract</td></tr>
          <tr><td>Managing your subscription and enforcing plan limits</td><td>Performance of contract</td></tr>
          <tr><td>Recording the date and version of the terms you accepted</td><td>Legal obligation and legitimate interest (proof of agreement)</td></tr>
          <tr><td>Account security (new device notice, signing a device out when you unlink it), abuse prevention and sign-in captcha</td><td>Legitimate interest (art. 6(1)(f))</td></tr>
          <tr><td>Diagnostics and product telemetry</td><td>Legitimate interest, with an off switch (section 1.4)</td></tr>
          <tr><td>Service communications and critical notices</td><td>Performance of contract</td></tr>
          <tr><td>Offers for Pro inside service notices</td><td>Legitimate interest and art. 21.2 LSSI (existing customer, similar own service), with a refusal in every message</td></tr>
          <tr><td>Tax obligations and requests from authorities</td><td>Legal obligation (art. 6(1)(c))</td></tr>
        </tbody>
      </table>
      <p>
        You may object at any time to processing based on legitimate interest. For telemetry,
        the objection is immediate and you exercise it yourself from the application settings.
      </p>

      <h2>3. Sub-processors</h2>
      <p>
        To operate the Service we rely on the providers listed on our
        <a href={$localeHref('/legal/subprocessors')}>sub-processors page</a>, which we keep
        current and where we announce additions and removals in advance. All are bound by a
        processing agreement under art. 28 GDPR.
      </p>
      <table>
        <thead>
          <tr><th>Provider</th><th>Function</th><th>Data hosted in</th></tr>
        </thead>
        <tbody>
          <tr><td>Supabase (Supabase Pte Ltd, on AWS)</td><td>Authentication</td><td>Frankfurt, Germany</td></tr>
          <tr><td>Hetzner (Hetzner Online GmbH)</td><td>API, database and save storage hosting</td><td>Falkenstein, Germany</td></tr>
          <tr><td>Cloudflare (Cloudflare, Inc.)</td><td>API proxy and protection</td><td>Cloudflare global network</td></tr>
          <tr><td>Cloudflare Turnstile (Cloudflare, Inc.)</td><td>Web sign-in captcha</td><td>Cloudflare global network</td></tr>
          <tr><td>GitHub Pages (Microsoft Corp.)</td><td>Public site hosting</td><td>CDN network</td></tr>
          <tr><td>Polar Software Inc.</td><td>Merchant of Record: charging, VAT, invoicing</td><td>United States</td></tr>
          <tr><td>Resend (Resend, Inc.)</td><td>Transactional email</td><td>European Union</td></tr>
        </tbody>
      </table>

      <h2>4. Location and international transfers</h2>
      <p>
        Your account, metadata, playtime and snapshots are
        <strong>stored in the European Union</strong>: the database and the files, on Hetzner
        servers in Falkenstein, Germany. Sign-in is served from Frankfurt. We do not replicate
        that content outside the EU.
      </p>
      <p>
        Some ancillary processing does involve providers established in the United States: the
        web sign-in <strong>captcha</strong> (Cloudflare Turnstile sees your IP address and
        browser signals), the <strong>API proxy</strong> (requests from the application go
        through Cloudflare's network, which sees your IP address and that traffic),
        <strong>delivery of the public site</strong> over CDN, and
        <strong>billing</strong> through Polar, which processes your payment data as an
        independent controller under its own policy. These transfers rely on the EU-U.S. Data
        Privacy Framework and, in the alternative, on standard contractual clauses approved by
        the European Commission.
      </p>

      <h2>5. How long we keep it</h2>
      <table>
        <thead>
          <tr><th>Data</th><th>Retention</th></tr>
        </thead>
        <tbody>
          <tr><td>Account, snapshots, metadata and playtime</td><td>While the account is active. A Free account that goes 3 months unused is deleted whole, with an email warning a month before</td></tr>
          <tr><td>Devices and their sessions</td><td>While the account is active; a device that has not connected for 90 days is removed on its own, and the session of an unlinked one is forgotten 7 days after it ends</td></tr>
          <tr><td>Account deleted by you</td><td>30-day reversible grace period, then permanent erasure</td></tr>
          <tr><td>Versions you delete or that the storage cleanup deletes</td><td>At once, with no recovery; their files leave storage within hours</td></tr>
          <tr><td>Games you archive</td><td>7 days recoverable, then final purge</td></tr>
          <tr><td>API technical logs (IP, user agent)</td><td>Up to 30 days</td></tr>
          <tr><td>Application diagnostic events</td><td>14 days</td></tr>
          <tr><td>Product telemetry (detection and Screen usage)</td><td>180 days</td></tr>
          <tr><td>AI decisions</td><td>90 days</td></tr>
          <tr><td>Which folder each device has each save in</td><td>Until you unlink the device or delete the save</td></tr>
          <tr><td>App usage and account milestones</td><td>2 years, or until you delete the account</td></tr>
          <tr><td>Record of email notices sent</td><td>Until what caused them is resolved; the cleanup one, 14 days after the last; the new device one, a day, and your choice not to receive it, for as long as the account exists</td></tr>
          <tr><td>Date you refused offers</td><td>For as long as the account exists</td></tr>
          <tr><td>Record of terms acceptance</td><td>For the duration of the relationship plus 5 years</td></tr>
          <tr><td>Billing</td><td>Kept by the Merchant of Record for the applicable tax periods</td></tr>
        </tbody>
      </table>

      <h2>6. Automated decisions</h2>
      <p>
        We make no automated decisions producing legal effects concerning you, and we do not
        profile you. One automated process is worth knowing about: <strong>storage
        cleanup</strong>, which deletes older versions once your usage crosses a threshold of
        your quota, always preserving the most recent version, any you have pinned, and a
        minimum per game. It is described in section 9 of the
        <a href={$localeHref('/legal/terms')}>Terms</a>.
      </p>

      <h2>7. Your rights</h2>
      <p>
        You have the right to access your data, rectify it, erase it, restrict or object to its
        processing, and receive it in a portable format. Many of these are automated in the
        product:
      </p>
      <ul>
        <li><strong>Access and portability</strong>: you can trigger a full export of your data from your account and download it when ready.</li>
        <li><strong>Erasure</strong>: you can delete the whole account from the Account section, with 30 days to change your mind.</li>
        <li><strong>Objection to telemetry</strong>: a switch in the application settings.</li>
      </ul>
      <p>
        For any other right, write to
        <a href="mailto:support@hoard.services">support@hoard.services</a>. We reply within one
        month at the latest. If you believe we have processed your data improperly, you may
        complain to the Spanish Data Protection Agency at
        <a href="https://www.aepd.es" target="_blank" rel="noopener">aepd.es</a> or to the
        supervisory authority of your country of residence.
      </p>

      <h2>8. Cookies and browser storage</h2>
      <p>
        The public site uses <strong>no tracking, advertising or third-party analytics
        cookies</strong>, and shares no data with social networks. We only use:
      </p>
      <ul>
        <li>browser local storage (localStorage) to keep you signed in;</li>
        <li>local storage to remember your language;</li>
        <li>on the sign-in page, the Cloudflare Turnstile captcha widget, which may store a temporary identifier in your browser for the sole purpose of telling you apart from a bot.</li>
      </ul>
      <p>
        All of it is strictly necessary to provide the service you request, and therefore
        requires no prior consent.
      </p>

      <h2>9. Children</h2>
      <p>
        The Service is not directed at anyone under 16, or under the applicable minimum
        digital-consent age in your country if higher. We do not knowingly collect data from
        children below that age; if you find such an account, write to us and we will delete it.
      </p>

      <h2>10. Security and incidents</h2>
      <p>
        All communication between the application and the server travels over TLS, and database
        backups are stored encrypted. The contents of your saves are not encrypted in storage.
        We store no plaintext passwords: authentication is
        delegated to Supabase, which applies strong hashing. We email you when a new device signs
        in to your account, and unlinking a device signs it out so it can no longer sync. API
        access is logged and service
        credentials are held in the operating system keyring. We apply least privilege for
        production access.
      </p>
      <p>
        Should a security breach occur that poses a risk to your rights, we will notify the
        Spanish supervisory authority within <strong>72 hours</strong> of becoming aware, and
        inform you without undue delay where the risk is high. No measure is infallible: we
        recommend not using the Service for legally sensitive data.
      </p>

      <h2>11. Changes to this Policy</h2>
      <p>
        We may update this Policy. Material changes will be notified by email and in the
        application at least 30 days in advance. The last-updated date in the header always
        indicates the version in force.
      </p>

      <h2>12. Contact</h2>
      <p>
        For any privacy question or to exercise your rights:
        <a href="mailto:support@hoard.services">support@hoard.services</a>.
      </p>
    {/if}
  </article>
</section>
