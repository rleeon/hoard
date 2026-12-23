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

<Seo path="/legal/terms" key="terms" />

<section class="mx-auto max-w-3xl px-4 pb-16 pt-16 sm:px-6 sm:pb-20 sm:pt-20 2xl:pt-12">
  <a
    href={$localeHref('/')}
    class="ring-focus inline-flex items-center gap-1.5 text-sm text-ink-soft transition-colors hover:text-ink"
  >
    <ArrowLeft class="h-4 w-4" />
    {$_('legal.back_home')}
  </a>

  <h1 class="mt-6 text-balance text-4xl font-semibold tracking-tight text-ink sm:text-5xl">
    {$_('legal.terms_title')}
  </h1>
  <p class="mt-3 text-sm text-ink-faint">{$_('legal.last_updated')}</p>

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
        Estos Términos rigen el uso del servicio Hoard ("Hoard", "el Servicio", "nosotros"),
        operado por <strong>Raimundo León Oliva</strong>, persona física residente en España,
        cuyos datos completos de identificación figuran en el
        <a href={$localeHref('/legal/notice')}>Aviso Legal</a>. Puedes escribirnos en
        <a href="mailto:support@hoard.services">support@hoard.services</a>.
      </p>
      <p>
        Al marcar la casilla de aceptación, crear una cuenta o usar el Servicio aceptas estos
        Términos y confirmas haber leído la
        <a href={$localeHref('/legal/privacy')}>Política de Privacidad</a>. Si no estás de
        acuerdo, no uses el Servicio. Guardamos la fecha y la versión del documento que
        aceptaste; puedes pedirnos ese registro cuando quieras.
      </p>

      <h2>1. Qué cubren estos Términos</h2>
      <p>
        Cubren el <strong>servicio gestionado</strong> que operamos en hoard.services y
        api.hoard.services. El software de Hoard es de código abierto y puedes ejecutarlo
        contra tu propio servidor: ese uso <strong>no</strong> se rige por estos Términos, sino
        exclusivamente por la licencia AGPL-3.0 (apartado 14).
      </p>

      <h2>2. Qué es Hoard</h2>
      <p>
        Hoard sincroniza y versiona partidas guardadas de videojuegos. La aplicación de
        escritorio (y, opcionalmente, la CLI y un servicio en segundo plano) detecta carpetas
        de guardado en tu equipo, genera instantáneas direccionadas por contenido (SHA-256),
        las cifra en tránsito, las sube a almacenamiento en la Unión Europea y te permite
        restaurar versiones anteriores en cualquiera de tus dispositivos.
      </p>
      <p>
        Junto al sync, el Servicio incluye funciones accesorias que pueden cambiar o
        retirarse: el registro de <strong>tiempo de juego</strong> por juego y día, y el
        resumen anual que se genera a partir de él; notificaciones, y la biblioteca con
        carátulas. El Servicio no está afiliado a ningún editor, plataforma ni tienda de
        videojuegos.
      </p>

      <h2>3. Aceptación, versión y cambios</h2>
      <p>
        La versión vigente de estos Términos es la que aparece con la fecha de última
        actualización al principio de esta página. Podemos modificarlos para reflejar cambios
        en el Servicio, en la ley o en nuestros proveedores.
      </p>
      <p>
        Los cambios <strong>sustanciales</strong> se anunciarán por correo electrónico y dentro
        de la aplicación con al menos <strong>30 días</strong> de antelación a su entrada en
        vigor. Si no los aceptas, puedes cancelar y exportar tus datos antes de esa fecha sin
        coste; si eres suscriptor de pago, te devolveremos la parte proporcional no consumida
        del periodo en curso. El uso del Servicio a partir de la fecha efectiva supone
        aceptación. Los cambios menores (correcciones, aclaraciones que no alteran tus
        derechos) pueden aplicarse de inmediato.
      </p>

      <h2>4. Cuenta y elegibilidad</h2>
      <p>
        Para usar el Servicio debes tener al menos <strong>16 años</strong>, o la edad mínima
        de consentimiento digital de tu país si es superior. Eres responsable de mantener
        seguras tus credenciales y de toda la actividad realizada bajo tu cuenta; avísanos de
        inmediato si sospechas de un acceso no autorizado.
      </p>
      <p>
        Una misma persona puede tener <strong>una sola cuenta gratuita</strong>. Las cuentas son
        personales e intransferibles: no puedes compartirlas ni cederlas.
      </p>

      <h2>5. Planes y límites</h2>
      <p>
        Los límites vigentes de cada plan se publican en
        <a href={$localeHref('/pricing')}>la página de precios</a>; los que figuran aquí son
        los aplicables en la fecha de este documento y pueden actualizarse conforme al
        apartado 3.
      </p>
      <table>
        <thead>
          <tr><th>Límite</th><th>Free</th><th>Pro</th></tr>
        </thead>
        <tbody>
          <tr><td>Almacenamiento</td><td>2 GB</td><td>100 GB (ampliable en tramos de 25 GB)</td></tr>
          <tr><td>Dispositivos</td><td>3</td><td>Sin límite</td></tr>
          <tr><td>Tamaño máximo por partida</td><td>1 GB (ajustable por el usuario entre 100 MB y 1,5 GB)</td><td>10 GB (ajustable a la baja)</td></tr>
          <tr><td>Transferencia por ventana de 15 min</td><td>5 GB</td><td>15 GB</td></tr>
        </tbody>
      </table>
      <p>
        Superar los límites de transferencia no borra nada: el Servicio responde pidiendo a la
        aplicación que espere y reanude más tarde. El plan Free se ofrece tal cual y sin
        compromiso alguno de nivel de servicio.
      </p>

      <h2>6. Precios, pagos e impuestos</h2>
      <p>
        El plan Pro es de pago, con facturación recurrente mensual o anual. Los precios
        mostrados a consumidores en la Unión Europea incluyen los impuestos aplicables.
      </p>
      <p>
        Los pagos los procesa <strong>Polar Software Inc.</strong> como Comerciante Registrado
        (Merchant of Record). Es Polar quien te cobra, emite la factura, liquida el IVA y
        gestiona los reembolsos, y sus condiciones de compra se te presentan en el momento del
        pago. <strong>No vemos ni almacenamos los datos de tu tarjeta.</strong> Podemos cambiar
        de proveedor de pagos avisándote conforme al apartado 3.
      </p>

      <h2>7. Cancelación, reembolsos y desistimiento</h2>
      <p>
        Puedes cancelar la suscripción en cualquier momento desde la sección Cuenta, sin dar
        explicaciones ni pagar penalización. La cancelación surte efecto al final del periodo
        ya facturado: conservas Pro hasta esa fecha y después pasas a Free automáticamente.
      </p>
      <p>
        Como consumidor en la Unión Europea dispones de <strong>14 días</strong> de derecho de
        desistimiento desde la contratación. Al iniciar el uso del Servicio dentro de ese plazo
        solicitas expresamente su ejecución inmediata y reconoces que
        <strong>pierdes el derecho de desistimiento</strong> una vez el Servicio se te ha
        prestado por completo durante el periodo contratado. Si desistes con el periodo ya
        empezado pero no consumido en su totalidad, se te reembolsará la parte proporcional.
        Las solicitudes se tramitan a través de Polar; escríbenos si necesitas ayuda.
      </p>

      <h2>8. Cambio y bajada de plan</h2>
      <p>
        Al subir de plan, el nuevo límite se aplica de inmediato. Al bajar de plan (o al
        vencer una suscripción) con más datos almacenados de los que permite el plan de
        destino, <strong>no borramos nada de golpe</strong>: mantenemos tu límite anterior
        durante un periodo de gracia de <strong>30 días</strong> para que puedas descargar,
        exportar o reducir lo que quieras conservar. La aplicación muestra la cuenta atrás.
        Transcurrido ese plazo se aplica el límite del nuevo plan y entra en juego el
        apartado 9.
      </p>

      <h2>9. Gestión automática del espacio</h2>
      <p>
        Para que tu cuenta no se bloquee al llenarse, el Servicio
        <strong>elimina automáticamente versiones antiguas</strong> cuando tu uso cruza un
        umbral del límite de tu plan (80 % en Free, 90 % en Pro). Esta limpieza automática:
      </p>
      <ul>
        <li>nunca borra la <strong>versión más reciente</strong> de un juego;</li>
        <li>nunca borra versiones que hayas <strong>fijado</strong>;</li>
        <li>respeta un mínimo de versiones conservadas por juego (1 en Free, 5 en Pro);</li>
        <li>empieza por las versiones más antiguas y más grandes, y por los juegos con más historial;</li>
        <li>no se activa por debajo del umbral: ahí no se borra absolutamente nada.</li>
      </ul>
      <p>
        Puedes además fijar tú mismo un tope de versiones por juego. Al aceptar estos Términos
        <strong>autorizas expresamente esta eliminación automática</strong>. Es tu
        responsabilidad vigilar el espacio disponible, que la aplicación muestra en todo
        momento, y conservar por tu cuenta lo que consideres irreemplazable (apartado 17).
      </p>

      <h2>10. Tu contenido</h2>
      <p>
        Los datos que subes —instantáneas de partidas, nombres de juegos, etiquetas y
        metadatos— <strong>son y siguen siendo tuyos</strong>. Nos concedes únicamente la
        licencia limitada, no exclusiva, mundial y revocable necesaria para almacenarlos,
        transmitirlos, comprimirlos, deduplicarlos y restaurártelos, con el único fin de
        operar el Servicio. Esa licencia se extingue cuando borras el contenido o la cuenta.
      </p>
      <p>
        <strong>No</strong> vendemos tu contenido, <strong>no</strong> lo compartimos con
        terceros salvo obligación legal, <strong>no</strong> lo usamos para publicidad y
        <strong>no</strong> lo usamos para entrenar modelos de inteligencia artificial. Puedes
        exportarlo o eliminarlo en cualquier momento desde tu cuenta.
      </p>
      <p>
        Garantizas que tienes derecho a subir lo que subes y que no infringe derechos de
        terceros. El Servicio está pensado para datos de partidas guardadas: no es un
        alojamiento de archivos de propósito general.
      </p>

      <h2>11. Uso aceptable</h2>
      <p>Aceptas no usar el Servicio para:</p>
      <ul>
        <li>subir contenido ilegal, que infrinja derechos de terceros, o cualquier cosa que no sean datos legítimos de partidas guardadas;</li>
        <li>distribuir malware, o material que resulte abusivo, difamatorio o que vulnere la intimidad de otra persona;</li>
        <li>eludir medidas técnicas de protección, sistemas antitrampas o restricciones de plataformas de terceros, ni obtener ventaja indebida en juegos en línea o competitivos;</li>
        <li>acceder o intentar acceder a cuentas, datos o infraestructura que no sean tuyos, ni sondear o poner a prueba la seguridad del Servicio salvo por el cauce del apartado 18;</li>
        <li>sobrecargar la infraestructura, saltarse las cuotas publicadas o automatizar el Servicio más allá de lo que hacen nuestros propios clientes;</li>
        <li>compartir una cuenta entre varias personas, o crear varias cuentas gratuitas para multiplicar los límites;</li>
        <li>revender, sublicenciar o rehospedar el servicio gestionado sin autorización escrita (el auto-alojamiento del software libre está permitido y es bienvenido: apartado 14).</li>
      </ul>
      <p>
        Podemos suspender o limitar cuentas que incumplan estas reglas, con aviso previo cuando
        sea razonable y sin él cuando haya riesgo inmediato para otros usuarios, para la
        infraestructura o para nosotros.
      </p>

      <h2>12. Retirada de contenido</h2>
      <p>
        Si crees que un contenido alojado en el Servicio infringe tus derechos, escríbenos a
        <a href="mailto:support@hoard.services">support@hoard.services</a> con el asunto
        "Retirada de contenido" e incluye: tus datos de contacto, la identificación del
        contenido, la explicación del derecho infringido, y una declaración de buena fe de que
        la reclamación es veraz. Revisamos estas solicitudes con prontitud y, cuando proceda,
        retiramos o bloqueamos el acceso al contenido e informamos al usuario afectado, que
        podrá replicar. Las reclamaciones manifiestamente infundadas o abusivas pueden ser
        desestimadas.
      </p>

      <h2>13. Propiedad intelectual</h2>
      <p>
        La marca Hoard, el logotipo, el diseño del sitio y los textos son propiedad del
        operador y no se ceden con la licencia del software. El código fuente del cliente y del
        servidor está disponible bajo <strong>AGPL-3.0</strong> en
        <a href="https://github.com/rleeon/hoard" target="_blank" rel="noopener">GitHub</a>.
      </p>
      <p>
        La aplicación usa un catálogo de rutas de guardado derivado del
        <a href="https://github.com/mtkennerly/ludusavi-manifest" target="_blank" rel="noopener"
          >manifiesto de Ludusavi</a
        >, cuyos datos proceden de
        <a href="https://www.pcgamingwiki.com/" target="_blank" rel="noopener">PCGamingWiki</a>
        y se distribuyen bajo licencia
        <a href="https://creativecommons.org/licenses/by-nc-sa/3.0/" target="_blank" rel="noopener"
          >CC BY-NC-SA 3.0</a
        >. Ese catálogo sigue estando sujeto a su licencia original y no queda cubierto por la
        licencia del resto del software.
      </p>

      <h2>14. Software libre y auto-alojamiento</h2>
      <p>
        Puedes auto-alojar el servidor de Hoard con el mismo binario que opera nuestra nube.
        En ese caso <strong>estos Términos no se te aplican</strong>: tu uso se rige por
        AGPL-3.0, el software se entrega sin garantía de ningún tipo, no prestamos soporte ni
        respondemos de su funcionamiento, y <strong>tú eres el responsable</strong> del
        tratamiento de los datos que alojes, incluidos los de terceros.
      </p>

      <h2>15. Disponibilidad y mantenimiento</h2>
      <p>
        Hacemos esfuerzos razonables para mantener el Servicio disponible, pero
        <strong>no garantizamos una disponibilidad ininterrumpida</strong> ni comprometemos
        contractualmente un porcentaje de tiempo activo. Podemos realizar tareas de
        mantenimiento, programadas o no, y avisaremos con antelación de las programadas cuando
        sea previsible que causen interrupción.
      </p>
      <p>
        Podemos modificar, limitar o retirar funciones accesorias del Servicio. Si retiramos
        una función significativa del plan de pago, te avisaremos conforme al apartado 3 y
        podrás cancelar con reembolso de la parte proporcional no consumida.
      </p>

      <h2>16. Seguridad</h2>
      <p>
        Aplicamos medidas técnicas y organizativas razonables, descritas en la
        <a href={$localeHref('/legal/privacy')}>Política de Privacidad</a>. Si detectas una
        vulnerabilidad, comunícanosla de forma responsable siguiendo nuestra
        <a href="https://github.com/rleeon/hoard/blob/main/SECURITY.md" target="_blank" rel="noopener"
          >política de divulgación</a
        >: no divulgues públicamente el fallo antes de que podamos corregirlo y no accedas a
        datos de otras personas. No emprenderemos acciones contra quien investigue de buena fe
        respetando esa política.
      </p>

      <h2>17. Copias de seguridad</h2>
      <p>
        Hoard mantiene copias de tus partidas en la nube, pero
        <strong>no sustituye a tu propia copia de seguridad</strong>. No garantizamos que los
        datos restaurados sean idénticos en todos los aspectos a los originales, en particular
        en juegos con guardados cifrados por hardware, ligados a una cuenta de plataforma o que
        reescriben sus ficheros mientras se sincronizan. Comprueba los archivos críticos antes
        de seguir jugando y conserva por tu cuenta lo que consideres irreemplazable.
      </p>

      <h2>18. Suspensión y terminación</h2>
      <p>
        Podemos suspender o terminar tu acceso si incumples estos Términos, si tu uso daña la
        infraestructura o a otros usuarios, o si nos lo exige la ley. Cuando la causa no te sea
        imputable, te avisaremos con antelación razonable y te permitiremos exportar tus datos;
        si tenías suscripción de pago, te reembolsaremos la parte proporcional no consumida.
      </p>
      <p>
        Puedes eliminar tu cuenta en cualquier momento desde la sección Cuenta. La eliminación
        abre un periodo de gracia de <strong>30 días</strong> durante el cual puedes
        reactivarla; pasado ese plazo, tus instantáneas y metadatos se borran de forma
        permanente e irreversible.
      </p>

      <p>
        <strong>Cuentas sin uso.</strong> Si una cuenta del plan gratuito pasa <strong>3
        meses</strong> sin usarse, la eliminamos junto con todo lo que guarda en la nube.
        Cuenta como uso tener Hoard en marcha con la sesión iniciada en ella, aunque no haya
        nada que sincronizar, o abrir la página de tu cuenta en la web. Un mes antes te
        escribiremos al email de la cuenta con la fecha exacta. Basta con abrir Hoard o la
        página de tu cuenta antes de esa fecha para conservarla, y los 3 meses vuelven a
        empezar. Las cuentas con un plan de pago nunca se eliminan por falta de uso. Esto no
        afecta a las partidas guardadas en tus dispositivos.
      </p>

      <h2>19. Garantías y limitación de responsabilidad</h2>
      <p>
        El Servicio se presta "tal cual" y "según disponibilidad". En la medida en que lo
        permita la ley, excluimos toda garantía implícita de comerciabilidad, idoneidad para
        un fin determinado o ausencia de errores.
      </p>
      <p>
        Nada en estos Términos excluye ni limita nuestra responsabilidad por dolo, culpa grave,
        muerte o daños personales, ni ninguno de tus derechos imperativos como consumidor.
        Fuera de esos casos, y en la medida permitida por la ley, nuestra responsabilidad total
        acumulada por cualquier reclamación relacionada con el Servicio se limita al importe
        que hayas pagado por él en los <strong>doce meses</strong> anteriores al hecho que dio
        origen a la reclamación, o a 50 euros si no has pagado nada. No respondemos del lucro
        cesante ni de daños indirectos.
      </p>

      <h2>20. Fuerza mayor</h2>
      <p>
        No respondemos de incumplimientos causados por hechos fuera de nuestro control
        razonable: caídas prolongadas de proveedores de infraestructura, cortes de red,
        catástrofes, conflictos, actos de autoridad o ataques informáticos a gran escala.
      </p>

      <h2>21. Cesión, acuerdo íntegro y nulidad parcial</h2>
      <p>
        No puedes ceder tu posición en este contrato sin nuestro consentimiento. Nosotros
        podemos cederlo en caso de transmisión del negocio, avisándote con antelación y sin
        merma de tus derechos; si no te conviene, podrás cancelar con reembolso proporcional.
        Estos Términos, junto con la Política de Privacidad y el Aviso Legal, constituyen el
        acuerdo íntegro entre las partes sobre el Servicio. Si una cláusula resulta nula, el
        resto sigue vigente.
      </p>

      <h2>22. Ley aplicable y reclamaciones</h2>
      <p>
        Estos Términos se rigen por la ley española, sin perjuicio de la protección imperativa
        que te otorgue la ley de tu lugar de residencia habitual dentro de la Unión Europea.
        Si eres consumidor, podrás acudir a los tribunales de tu domicilio.
      </p>
      <p>
        Antes de acudir a los tribunales te agradecemos que nos escribas: casi todo se resuelve
        por correo. Para reclamaciones en línea, la Comisión Europea ofrece una plataforma de
        resolución en
        <a href="https://ec.europa.eu/consumers/odr" target="_blank" rel="noopener"
          >ec.europa.eu/consumers/odr</a
        >.
      </p>

      <h2>23. Contacto</h2>
      <p>
        Cualquier consulta sobre estos Términos:
        <a href="mailto:support@hoard.services">support@hoard.services</a>. Los datos completos
        del prestador figuran en el <a href={$localeHref('/legal/notice')}>Aviso Legal</a>.
      </p>
    {:else}
      <p>
        These Terms govern use of the Hoard service ("Hoard", "the Service", "we"), operated by
        <strong>Raimundo León Oliva</strong>, a natural person resident in Spain, whose full
        identification details appear in the
        <a href={$localeHref('/legal/notice')}>Legal Notice</a>. You can reach us at
        <a href="mailto:support@hoard.services">support@hoard.services</a>.
      </p>
      <p>
        By ticking the acceptance box, creating an account or using the Service you accept
        these Terms and confirm you have read the
        <a href={$localeHref('/legal/privacy')}>Privacy Policy</a>. If you do not agree, do not
        use the Service. We record the date and the document version you accepted; you may ask
        us for that record at any time.
      </p>

      <h2>1. What these Terms cover</h2>
      <p>
        They cover the <strong>managed service</strong> we operate at hoard.services and
        api.hoard.services. Hoard's software is open source and you may run it against your own
        server: that use is <strong>not</strong> governed by these Terms but solely by the
        AGPL-3.0 licence (section 14).
      </p>

      <h2>2. What Hoard is</h2>
      <p>
        Hoard syncs and versions video game save files. The desktop application (and,
        optionally, the CLI and a background service) detects save folders on your machine,
        produces content-addressed snapshots (SHA-256), encrypts them in transit, uploads them
        to storage in the European Union and lets you restore previous versions on any of your
        devices.
      </p>
      <p>
        Alongside sync, the Service includes ancillary features that may change or be
        withdrawn: <strong>playtime</strong> tracking per game and day, and the yearly recap
        built from it; notifications, and the library with cover art. The Service is not
        affiliated with any game publisher, platform or store.
      </p>

      <h2>3. Acceptance, version and changes</h2>
      <p>
        The version of these Terms in force is the one carrying the last-updated date at the
        top of this page. We may amend them to reflect changes in the Service, in the law or in
        our providers.
      </p>
      <p>
        <strong>Material</strong> changes will be announced by email and in the application at
        least <strong>30 days</strong> before they take effect. If you do not accept them you
        may cancel and export your data before that date at no cost; if you are a paying
        subscriber we will refund the unused pro-rata share of the current period. Using the
        Service after the effective date constitutes acceptance. Minor changes (corrections,
        clarifications that do not alter your rights) may apply immediately.
      </p>

      <h2>4. Account and eligibility</h2>
      <p>
        To use the Service you must be at least <strong>16 years old</strong>, or the minimum
        digital-consent age in your country if higher. You are responsible for keeping your
        credentials secure and for all activity under your account; tell us immediately if you
        suspect unauthorised access.
      </p>
      <p>
        One person may hold <strong>only one free account</strong>. Accounts are personal and
        non-transferable: you may not share or assign them.
      </p>

      <h2>5. Plans and limits</h2>
      <p>
        The limits in force for each plan are published on the
        <a href={$localeHref('/pricing')}>pricing page</a>; those below are the ones applicable
        on the date of this document and may be updated under section 3.
      </p>
      <table>
        <thead>
          <tr><th>Limit</th><th>Free</th><th>Pro</th></tr>
        </thead>
        <tbody>
          <tr><td>Storage</td><td>2 GB</td><td>100 GB (expandable in 25 GB steps)</td></tr>
          <tr><td>Devices</td><td>3</td><td>Unlimited</td></tr>
          <tr><td>Maximum size per save</td><td>1 GB (user-adjustable between 100 MB and 1.5 GB)</td><td>10 GB (adjustable downwards)</td></tr>
          <tr><td>Transfer per 15-minute window</td><td>5 GB</td><td>15 GB</td></tr>
        </tbody>
      </table>
      <p>
        Exceeding transfer limits deletes nothing: the Service simply asks the application to
        wait and resume later. The Free plan is offered as is, with no service-level
        commitment whatsoever.
      </p>

      <h2>6. Prices, payments and taxes</h2>
      <p>
        The Pro plan is paid, billed monthly or annually on a recurring basis. Prices shown to
        consumers in the European Union include applicable taxes.
      </p>
      <p>
        Payments are processed by <strong>Polar Software Inc.</strong> as Merchant of Record.
        Polar charges you, issues the invoice, settles VAT and handles refunds, and its
        purchase terms are presented to you at checkout.
        <strong>We never see or store your card details.</strong> We may change payment
        provider on notice under section 3.
      </p>

      <h2>7. Cancellation, refunds and withdrawal</h2>
      <p>
        You can cancel your subscription at any time from the Account section, with no
        explanation and no penalty. Cancellation takes effect at the end of the period already
        billed: you keep Pro until that date and then move to Free automatically.
      </p>
      <p>
        As an EU consumer you have a <strong>14-day</strong> right of withdrawal from purchase.
        By starting to use the Service within that window you expressly request its immediate
        performance and acknowledge that you
        <strong>lose the right of withdrawal</strong> once the Service has been fully supplied
        for the period purchased. If you withdraw with the period started but not fully
        consumed, you will be refunded the pro-rata share. Requests are handled through Polar;
        write to us if you need help.
      </p>

      <h2>8. Plan changes and downgrades</h2>
      <p>
        On upgrade, the new limit applies immediately. On downgrade (or when a subscription
        lapses) while storing more data than the target plan allows, we
        <strong>do not delete anything at once</strong>: we keep your previous limit for a
        grace period of <strong>30 days</strong> so you can download, export or trim whatever
        you want to keep. The application shows the countdown. After that, the new plan's limit
        applies and section 9 comes into play.
      </p>

      <h2>9. Automatic storage management</h2>
      <p>
        So your account does not lock up when it fills, the Service
        <strong>automatically deletes older versions</strong> once your usage crosses a
        threshold of your plan's limit (80% on Free, 90% on Pro). This automatic cleanup:
      </p>
      <ul>
        <li>never deletes the <strong>most recent version</strong> of a game;</li>
        <li>never deletes versions you have <strong>pinned</strong>;</li>
        <li>keeps a minimum number of versions per game (1 on Free, 5 on Pro);</li>
        <li>starts with the oldest and largest versions, and with the games hoarding the most history;</li>
        <li>does not run below the threshold: nothing at all is deleted there.</li>
      </ul>
      <p>
        You may also set your own cap on versions per game. By accepting these Terms you
        <strong>expressly authorise this automatic deletion</strong>. It is your
        responsibility to watch the available space, which the application shows at all times,
        and to keep your own copy of anything you consider irreplaceable (section 17).
      </p>

      <h2>10. Your content</h2>
      <p>
        The data you upload — save snapshots, game names, labels and metadata —
        <strong>is and remains yours</strong>. You grant us only the limited, non-exclusive,
        worldwide, revocable licence needed to store, transmit, compress, deduplicate and
        restore it, for the sole purpose of operating the Service. That licence ends when you
        delete the content or the account.
      </p>
      <p>
        We do <strong>not</strong> sell your content, do <strong>not</strong> share it with
        third parties except where legally required, do <strong>not</strong> use it for
        advertising and do <strong>not</strong> use it to train artificial intelligence models.
        You can export or delete it at any time from your account.
      </p>
      <p>
        You warrant that you have the right to upload what you upload and that it infringes no
        third-party rights. The Service is meant for save data: it is not general-purpose file
        hosting.
      </p>

      <h2>11. Acceptable use</h2>
      <p>You agree not to use the Service to:</p>
      <ul>
        <li>upload illegal content, content infringing third-party rights, or anything other than legitimate save data;</li>
        <li>distribute malware, or material that is abusive, defamatory or invasive of another person's privacy;</li>
        <li>circumvent technical protection measures, anti-cheat systems or third-party platform restrictions, or gain unfair advantage in online or competitive games;</li>
        <li>access or attempt to access accounts, data or infrastructure that are not yours, or probe or test the Service's security other than through section 16;</li>
        <li>overload the infrastructure, bypass published quotas, or automate the Service beyond what our own clients do;</li>
        <li>share one account between several people, or create multiple free accounts to multiply the limits;</li>
        <li>resell, sublicense or rehost the managed service without written authorisation (self-hosting the open source software is allowed and welcome: section 14).</li>
      </ul>
      <p>
        We may suspend or limit accounts that breach these rules, with prior notice where
        reasonable and without it where there is immediate risk to other users, to the
        infrastructure or to us.
      </p>

      <h2>12. Content takedown</h2>
      <p>
        If you believe content hosted on the Service infringes your rights, write to
        <a href="mailto:support@hoard.services">support@hoard.services</a> with the subject
        "Content takedown" and include: your contact details, identification of the content, an
        explanation of the right infringed, and a good-faith statement that the claim is
        truthful. We review such requests promptly and, where warranted, remove or block access
        to the content and inform the affected user, who may respond. Manifestly unfounded or
        abusive claims may be rejected.
      </p>

      <h2>13. Intellectual property</h2>
      <p>
        The Hoard mark, logo, site design and copy are the operator's property and are not
        granted along with the software licence. Client and server source code is available
        under <strong>AGPL-3.0</strong> on
        <a href="https://github.com/rleeon/hoard" target="_blank" rel="noopener">GitHub</a>.
      </p>
      <p>
        The application uses a save-path catalogue derived from the
        <a href="https://github.com/mtkennerly/ludusavi-manifest" target="_blank" rel="noopener"
          >Ludusavi manifest</a
        >, whose data comes from
        <a href="https://www.pcgamingwiki.com/" target="_blank" rel="noopener">PCGamingWiki</a>
        and is distributed under the
        <a href="https://creativecommons.org/licenses/by-nc-sa/3.0/" target="_blank" rel="noopener"
          >CC BY-NC-SA 3.0</a
        > licence. That catalogue remains subject to its original licence and is not covered by
        the licence of the rest of the software.
      </p>

      <h2>14. Open source and self-hosting</h2>
      <p>
        You may self-host the Hoard server with the same binary that powers our cloud. In that
        case <strong>these Terms do not apply to you</strong>: your use is governed by
        AGPL-3.0, the software is provided with no warranty of any kind, we provide no support
        and accept no responsibility for its operation, and <strong>you are the controller</strong>
        of the data you host, including anyone else's.
      </p>

      <h2>15. Availability and maintenance</h2>
      <p>
        We make reasonable efforts to keep the Service available, but we
        <strong>do not guarantee uninterrupted availability</strong> and make no contractual
        uptime commitment. We may carry out maintenance, scheduled or not, and will give
        advance notice of scheduled work likely to cause disruption.
      </p>
      <p>
        We may modify, limit or withdraw ancillary features. If we withdraw a significant
        feature of the paid plan we will notify you under section 3 and you may cancel with a
        pro-rata refund of the unused period.
      </p>

      <h2>16. Security</h2>
      <p>
        We apply reasonable technical and organisational measures, described in the
        <a href={$localeHref('/legal/privacy')}>Privacy Policy</a>. If you find a
        vulnerability, report it responsibly under our
        <a href="https://github.com/rleeon/hoard/blob/main/SECURITY.md" target="_blank" rel="noopener"
          >disclosure policy</a
        >: do not publish the flaw before we can fix it, and do not access other people's data.
        We will not pursue anyone researching in good faith within that policy.
      </p>

      <h2>17. Backups</h2>
      <p>
        Hoard keeps copies of your saves in the cloud, but it
        <strong>is not a replacement for your own backup</strong>. We do not warrant that
        restored data will be identical in every respect to the original, particularly for
        games with hardware-encrypted saves, saves tied to a platform account, or games that
        rewrite their files while syncing. Check critical files before resuming play and keep
        your own copy of anything irreplaceable.
      </p>

      <h2>18. Suspension and termination</h2>
      <p>
        We may suspend or terminate your access if you breach these Terms, if your use harms
        the infrastructure or other users, or if the law requires it. Where the cause is not
        attributable to you, we will give reasonable advance notice and let you export your
        data; if you were a paying subscriber we will refund the unused pro-rata share.
      </p>
      <p>
        You can delete your account at any time from the Account section. Deletion opens a
        <strong>30-day</strong> grace period during which you can reactivate it; after that,
        your snapshots and metadata are permanently and irreversibly erased.
      </p>

      <p>
        <strong>Unused accounts.</strong> If a Free account goes <strong>3 months</strong>
        without being used, we delete it along with everything it holds in the cloud. Use means
        Hoard running signed in to it, even with nothing to sync, or opening your account page
        on the website. A month before, we email the account's address with the exact date.
        Opening Hoard or your account page before then keeps the account, and the 3 months
        start over. Accounts on a paid plan are never deleted for lack of use. This does not
        touch the saves on your devices.
      </p>

      <h2>19. Warranties and limitation of liability</h2>
      <p>
        The Service is provided "as is" and "as available". To the extent permitted by law, we
        disclaim all implied warranties of merchantability, fitness for a particular purpose or
        freedom from error.
      </p>
      <p>
        Nothing in these Terms excludes or limits our liability for wilful misconduct, gross
        negligence, death or personal injury, nor any of your mandatory consumer rights.
        Outside those cases, and to the extent permitted by law, our total aggregate liability
        for any claim relating to the Service is limited to the amount you have paid for it in
        the <strong>twelve months</strong> preceding the event giving rise to the claim, or to
        EUR 50 if you have paid nothing. We are not liable for lost profits or indirect damage.
      </p>

      <h2>20. Force majeure</h2>
      <p>
        We are not liable for failures caused by events beyond our reasonable control:
        prolonged infrastructure-provider outages, network failures, disasters, conflicts, acts
        of authority or large-scale cyberattacks.
      </p>

      <h2>21. Assignment, entire agreement and severability</h2>
      <p>
        You may not assign your position under this contract without our consent. We may assign
        it in case of a business transfer, on prior notice and without diminishing your rights;
        if that does not suit you, you may cancel with a pro-rata refund. These Terms, together
        with the Privacy Policy and the Legal Notice, constitute the entire agreement between
        the parties regarding the Service. If a clause is held void, the rest remains in force.
      </p>

      <h2>22. Governing law and complaints</h2>
      <p>
        These Terms are governed by Spanish law, without prejudice to the mandatory protection
        afforded by the law of your habitual residence within the European Union. If you are a
        consumer, you may bring proceedings before the courts of your domicile.
      </p>
      <p>
        Before going to court, please write to us: almost everything is resolved by email. For
        online disputes, the European Commission provides a resolution platform at
        <a href="https://ec.europa.eu/consumers/odr" target="_blank" rel="noopener"
          >ec.europa.eu/consumers/odr</a
        >.
      </p>

      <h2>23. Contact</h2>
      <p>
        Any question about these Terms:
        <a href="mailto:support@hoard.services">support@hoard.services</a>. Full details of the
        provider appear in the <a href={$localeHref('/legal/notice')}>Legal Notice</a>.
      </p>
    {/if}
  </article>
</section>
