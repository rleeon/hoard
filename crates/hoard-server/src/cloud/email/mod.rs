//! Transactional email via Resend's HTTP API.
//!
//! Delivery is best-effort and *optional*: with no `cloud.email.api_key`
//! configured every caller still does its real work and the message is simply
//! skipped, so a fresh deploy works before an email provider is provisioned.
//! Nothing here is ever the only way a user learns something: each notice has
//! an in-app counterpart.
//!
//! # Where the words live
//!
//! Not in this file. Each message is a pair of files in `templates/`:
//!
//! * `<name>.txt`, the plain-text part. **The first line is the subject**,
//!   then a blank line, then the body. Editing copy means editing this file
//!   and nothing else.
//! * `<name>.html`, the HTML part: the `<tr>` rows that drop into
//!   `layout.html`, which carries the header, the footer and the chrome.
//!
//! Both are wrapped by `layout.txt` / `layout.html`. Values are interpolated
//! as `{{name}}` and are HTML-escaped on the way into the HTML part, so a
//! template can hold a user-supplied game name without further thought.
//!
//! Tables and inline styles are not nostalgia: Gmail drops `<style>` blocks
//! and most clients ignore anything cleverer.
//!
//! # Language
//!
//! Messages go out in English because `profiles` has no language column yet;
//! filling one needs a client release. The footer links every message to its
//! own page on the site, which *is* translated, so a reader who does not read
//! English has somewhere to go. See `notice_url`.

use super::incidents::{self, Kind};
use crate::config::EmailConfig;
use anyhow::Result;
use time::OffsetDateTime;

const RESEND_ENDPOINT: &str = "https://api.resend.com/emails";

/// Where the translated explanation of each notice lives. Cloud-only, so the
/// public site is a fair constant; self-hosters who turn email on get links to
/// the same public explanation, which is the useful thing to read anyway.
const SITE: &str = "https://hoard.services";

/// Attempts per message. Resend is not in anyone's critical path, but a single
/// 502 losing a "your account is full" notice is worth one cheap retry.
const ATTEMPTS: u32 = 2;
const RETRY_DELAY: std::time::Duration = std::time::Duration::from_secs(3);

/// One message's two parts plus the slug of its page on the site.
#[derive(Clone, Copy)]
pub struct Template {
    text: &'static str,
    html: &'static str,
    /// Path under `SITE` for the translated version, or `""` for none.
    notice: &'static str,
}

/// Bind a template name to its files at compile time, so a typo or a deleted
/// file is a build error rather than an email that goes out half-rendered.
macro_rules! template {
    ($name:literal, $notice:literal) => {
        Template {
            text: include_str!(concat!("templates/", $name, ".txt")),
            html: include_str!(concat!("templates/", $name, ".html")),
            notice: $notice,
        }
    };
}

const LAYOUT_TEXT: &str = include_str!("templates/layout.txt");
const LAYOUT_HTML: &str = include_str!("templates/layout.html");

const EXPORT_READY: Template = template!("export_ready", "/notices/export-ready");
const STORAGE_PURGE_STARTED: Template =
    template!("storage_purge_started", "/notices/storage-purge-started");
const STORAGE_FULL: Template = template!("storage_full", "/notices/storage-full");
const SAVE_TOO_LARGE: Template = template!("save_too_large", "/notices/save-too-large");
const ARCHIVE_EXPIRING: Template = template!("archive_expiring", "/notices/archive-expiring");
const DEVICES_FULL: Template = template!("devices_full", "/notices/devices-full");
const PASS_EXPIRING: Template = template!("pass_expiring", "/notices/pass-expiring");
const PASS_ENDED: Template = template!("pass_ended", "/notices/pass-ended");
const NEW_DEVICE: Template = template!("new_device", "/notices/new-device");
const DORMANT_POLICY: Template = template!("dormant_policy", "/notices/unused-accounts");
const DORMANT_WARNING: Template = template!("dormant_warning", "/notices/unused-account");

/// True when the config has enough to actually send (key + from address).
pub fn is_configured(cfg: &EmailConfig) -> bool {
    !cfg.api_key.is_empty() && !cfg.from.is_empty()
}

/// Send the "export ready" email. Returns `Ok(false)` (a no-op, not an error)
/// when email isn't configured, so callers can fire-and-log without special
/// casing the disabled path.
pub async fn send_export_ready(
    cfg: &EmailConfig,
    to: &str,
    offers: Option<uuid::Uuid>,
    download_url: &str,
    expires: OffsetDateTime,
) -> Result<bool> {
    let expires = expires
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default();
    send(
        cfg,
        to,
        offers,
        EXPORT_READY,
        &[("download_url", download_url), ("expires", &expires)],
    )
    .await
}

/// "Old versions are going." Repeats daily while the purge keeps running, and
/// carries the link that ends it.
#[allow(clippy::too_many_arguments)]
pub async fn send_storage_purge_started(
    cfg: &EmailConfig,
    to: &str,
    offers: Option<uuid::Uuid>,
    used: i64,
    limit: i64,
    deleted_versions: usize,
    deleted_games: usize,
    mute_token: uuid::Uuid,
) -> Result<bool> {
    let percent = if limit > 0 { used * 100 / limit } else { 100 };
    send(
        cfg,
        to,
        offers,
        STORAGE_PURGE_STARTED,
        &[
            ("used", &fmt_bytes(used)),
            ("limit", &fmt_bytes(limit)),
            ("percent", &percent.to_string()),
            ("deleted_versions", &deleted_versions.to_string()),
            ("deleted_games", &deleted_games.to_string()),
            ("mute_url", &format!("{SITE}/notices/mute?t={mute_token}")),
        ],
    )
    .await
}

/// "This backup did not fit." The 402, and it names the game rather than
/// claiming the account is full: the quota check rejects an upload that does
/// not fit, which can happen with most of the plan still free.
///
/// `reminders_off` is the token of the link that stops the weekly repeat, and
/// `None` once the reader has used it: the paragraph promising more emails goes
/// with it.
#[allow(clippy::too_many_arguments)]
pub async fn send_storage_full(
    cfg: &EmailConfig,
    to: &str,
    offers: Option<uuid::Uuid>,
    game_slug: &str,
    requested: i64,
    used: i64,
    limit: i64,
    reminders_off: Option<uuid::Uuid>,
) -> Result<bool> {
    let reminders_url = reminders_off
        .map(|t| format!("{SITE}/notices/mute?t={t}&k=storage-full"))
        .unwrap_or_default();
    send_with(
        cfg,
        to,
        offers,
        STORAGE_FULL,
        &[
            ("game", &prettify_slug(game_slug)),
            ("requested", &fmt_bytes(requested)),
            ("used", &fmt_bytes(used)),
            ("limit", &fmt_bytes(limit)),
            ("free", &fmt_bytes((limit - used).max(0))),
            ("reminders_url", &reminders_url),
        ],
        &[("reminders", reminders_off.is_some())],
    )
    .await
}

/// "This one game is over the per-game cap." Once per save.
#[allow(clippy::too_many_arguments)]
pub async fn send_save_too_large(
    cfg: &EmailConfig,
    to: &str,
    offers: Option<uuid::Uuid>,
    game_slug: &str,
    size: i64,
    limit: i64,
    plan: &str,
    pro_limit: i64,
) -> Result<bool> {
    send(
        cfg,
        to,
        offers,
        SAVE_TOO_LARGE,
        &[
            ("game", &prettify_slug(game_slug)),
            ("size", &fmt_bytes(size)),
            ("limit", &fmt_bytes(limit)),
            ("plan", &prettify_slug(plan)),
            ("pro_limit", &fmt_bytes(pro_limit)),
        ],
    )
    .await
}

/// "Your archived game is about to go." Once per save, days before the cron.
#[allow(clippy::too_many_arguments)]
pub async fn send_archive_expiring(
    cfg: &EmailConfig,
    to: &str,
    offers: Option<uuid::Uuid>,
    game_slug: &str,
    days: i64,
    archived_on: &str,
    delete_on: &str,
    versions: i64,
    size: i64,
) -> Result<bool> {
    send(
        cfg,
        to,
        offers,
        ARCHIVE_EXPIRING,
        &[
            ("game", &prettify_slug(game_slug)),
            ("days", &days.to_string()),
            ("archived_on", archived_on),
            ("delete_on", delete_on),
            ("versions", &versions.to_string()),
            ("size", &fmt_bytes(size)),
        ],
    )
    .await
}

/// "Every device slot is taken." Once, until one frees up.
#[allow(clippy::too_many_arguments)]
pub async fn send_devices_full(
    cfg: &EmailConfig,
    to: &str,
    offers: Option<uuid::Uuid>,
    device_name: &str,
    device_os: &str,
    used: i64,
    limit: i64,
    plan: &str,
) -> Result<bool> {
    send(
        cfg,
        to,
        offers,
        DEVICES_FULL,
        &[
            ("device_name", device_name),
            ("device_os", device_os),
            ("used", &used.to_string()),
            ("limit", &limit.to_string()),
            ("plan", &prettify_slug(plan)),
        ],
    )
    .await
}

/// "Your year of Pro ends in N days." Four of them before the end of a pass.
///
/// No `offers` parameter: the reader is Pro, and the link to buy another year
/// is the content of the message, not a pitch stuck onto a notice.
pub async fn send_pass_expiring(
    cfg: &EmailConfig,
    to: &str,
    days: i64,
    end: &str,
    until: &str,
) -> Result<bool> {
    send(
        cfg,
        to,
        None,
        PASS_EXPIRING,
        &[("days", &fmt_days(days)), ("end", end), ("until", until)],
    )
    .await
}

/// "Your year ended; Pro until {until}." Weekly through the grace month.
pub async fn send_pass_ended(
    cfg: &EmailConfig,
    to: &str,
    days: i64,
    end: &str,
    until: &str,
) -> Result<bool> {
    send(
        cfg,
        to,
        None,
        PASS_ENDED,
        &[("days", &fmt_days(days)), ("end", end), ("until", until)],
    )
    .await
}

/// "A machine just signed in." Goes to every plan, with no offer: it is about
/// who can reach the account, and a pitch next to that would read as a trick.
pub async fn send_new_device(
    cfg: &EmailConfig,
    to: &str,
    device_name: &str,
    device_os: &str,
    when: OffsetDateTime,
    mute_token: uuid::Uuid,
) -> Result<bool> {
    let when = when
        .format(time::macros::format_description!(
            "[day] [month repr:short] [year], [hour]:[minute] UTC"
        ))
        .unwrap_or_default();
    send(
        cfg,
        to,
        None,
        NEW_DEVICE,
        &[
            ("device_name", device_name),
            ("device_os", device_os),
            ("when", &when),
            (
                "mute_url",
                &format!("{SITE}/notices/mute?t={mute_token}&k=new-device"),
            ),
        ],
    )
    .await
}

/// "Free accounts nobody uses get deleted after three months, since this
/// date." Once, to the Free accounts in use when the rule came in: the ones
/// already gone hear of it in their warning. No offer: a pitch inside a change
/// of terms reads as the reason for it.
pub async fn send_dormant_policy(cfg: &EmailConfig, to: &str, effective_on: &str) -> Result<bool> {
    send_with(
        cfg,
        to,
        None,
        DORMANT_POLICY,
        &[("effective_on", effective_on)],
        &[],
    )
    .await
}

/// "Yours goes on this date unless you open Hoard." A month before the
/// deletion, and the only warning there is: an account this far gone has no
/// app open to show anything in.
#[allow(clippy::too_many_arguments)]
pub async fn send_dormant_warning(
    cfg: &EmailConfig,
    to: &str,
    last_seen: &str,
    delete_on: &str,
    in_terms_since: &str,
    games: i64,
    versions: i64,
    size: i64,
) -> Result<bool> {
    let has_saves = games > 0;
    send_with(
        cfg,
        to,
        None,
        DORMANT_WARNING,
        &[
            ("last_seen", last_seen),
            ("delete_on", delete_on),
            ("in_terms_since", in_terms_since),
            ("games", &games.to_string()),
            ("versions", &versions.to_string()),
            ("size", &fmt_bytes(size)),
        ],
        &[("saves", has_saves), ("no_saves", !has_saves)],
    )
    .await
}

/// "1 day", "14 days". The last reminder before a pass ends lands with a day
/// to go, and a subject reading "1 days" is the kind of thing people notice.
fn fmt_days(n: i64) -> String {
    if n == 1 {
        "1 day".to_string()
    } else {
        format!("{n} days")
    }
}

/// Bytes the way the app writes them, so an email and the storage screen agree.
fn fmt_bytes(n: i64) -> String {
    const KB: f64 = 1024.0;
    let n = n.max(0) as f64;
    let (val, unit) = if n >= KB * KB * KB {
        (n / (KB * KB * KB), "GB")
    } else if n >= KB * KB {
        (n / (KB * KB), "MB")
    } else if n >= KB {
        (n / KB, "KB")
    } else {
        return format!("{n:.0} B");
    };
    // One decimal below 10 ("1.7 GB"), none above ("512 MB"): the extra digit
    // stops mattering exactly when the number gets big.
    if val < 10.0 {
        format!("{val:.1} {unit}")
    } else {
        format!("{val:.0} {unit}")
    }
}

/// `cyberpunk-2077` in the database, "Cyberpunk 2077" in a sentence. Slugs are
/// all we store, and a raw one in a subject line reads like a bug report.
fn prettify_slug(slug: &str) -> String {
    slug.split(['-', '_'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Render `tpl` with `vars` and hand it to Resend.
///
/// `Ok(false)` means "email is switched off", which is a normal state and not
/// a failure. An error means the message was meant to go out and did not.
/// `offers` is the reader's opt-out token when the message may carry an offer
/// for Pro, and `None` when it must not: they said no, or they already pay.
async fn send(
    cfg: &EmailConfig,
    to: &str,
    offers: Option<uuid::Uuid>,
    tpl: Template,
    vars: &[(&str, &str)],
) -> Result<bool> {
    send_with(cfg, to, offers, tpl, vars, &[]).await
}

/// [`send`] for a template with optional sections of its own besides the
/// offer: each `(name, keep)` keeps or drops its `{{#name}}...{{/name}}`.
async fn send_with(
    cfg: &EmailConfig,
    to: &str,
    offers: Option<uuid::Uuid>,
    tpl: Template,
    vars: &[(&str, &str)],
    sections: &[(&str, bool)],
) -> Result<bool> {
    if !is_configured(cfg) {
        return Ok(false);
    }
    let msg = render_with(tpl, vars, offers, sections);
    let client = reqwest::Client::new();
    let payload = serde_json::json!({
        "from": cfg.from,
        "to": [to],
        "subject": msg.subject,
        "html": msg.html,
        "text": msg.text,
    });

    let mut last: Option<anyhow::Error> = None;
    for attempt in 1..=ATTEMPTS {
        match post(&client, cfg, &payload).await {
            Ok(()) => return Ok(true),
            Err(e) => {
                // Only a transport hiccup or Resend having a bad minute is
                // worth repeating. A 4xx is our own payload and will be just
                // as wrong the second time.
                let retryable = e.retryable && attempt < ATTEMPTS;
                tracing::warn!(attempt, retryable, error = %e.inner, "email send failed");
                last = Some(e.inner);
                if !retryable {
                    break;
                }
                tokio::time::sleep(RETRY_DELAY).await;
            }
        }
    }
    incidents::record(Kind::Other, "email send failed");
    Err(last.unwrap_or_else(|| anyhow::anyhow!("email send failed")))
}

/// A send failure plus whether trying again could plausibly help.
struct SendError {
    inner: anyhow::Error,
    retryable: bool,
}

async fn post(
    client: &reqwest::Client,
    cfg: &EmailConfig,
    payload: &serde_json::Value,
) -> std::result::Result<(), SendError> {
    let resp = client
        .post(RESEND_ENDPOINT)
        .bearer_auth(&cfg.api_key)
        .json(payload)
        .send()
        .await
        .map_err(|e| SendError {
            inner: anyhow::Error::new(e).context("resend send"),
            retryable: true,
        })?;

    let status = resp.status();
    if status.is_success() {
        return Ok(());
    }
    let body = resp.text().await.unwrap_or_default();
    Err(SendError {
        inner: anyhow::anyhow!("resend returned {status}: {body}"),
        retryable: status.as_u16() == 429 || status.is_server_error(),
    })
}

/// A rendered message, ready to post.
struct Rendered {
    subject: String,
    text: String,
    html: String,
}

/// Every optional section switched on, so a test checks the whole of each
/// message. A test about one section being off goes through `render_with`.
#[cfg(test)]
fn render(tpl: Template, vars: &[(&str, &str)], offers: Option<uuid::Uuid>) -> Rendered {
    render_with(tpl, vars, offers, &[("reminders", true)])
}

/// Fill `tpl` in, wrap it in the layout, and split the subject off the text
/// part's first line.
fn render_with(
    tpl: Template,
    vars: &[(&str, &str)],
    offers: Option<uuid::Uuid>,
    sections: &[(&str, bool)],
) -> Rendered {
    let notice_url = if tpl.notice.is_empty() {
        format!("{SITE}/")
    } else {
        format!("{SITE}{}", tpl.notice)
    };
    let offers_url = offers
        .map(|t| format!("{SITE}/notices/no-offers?t={t}"))
        .unwrap_or_default();

    // The offer sections come out first, while everything in hand is still a
    // template of ours, and the two URLs go in at the same moment. A value is
    // data: a device name is whatever the client sent, and a game name is
    // whatever the folder was called, and neither may open a section, close one,
    // or land on the reader's own opt-out link. Cutting afterwards left all
    // three a `{{` away.
    let keep = offers.is_some();
    let mut tpl_text = offer_sections(tpl.text, keep);
    let mut tpl_html = offer_sections(tpl.html, keep);
    for &(name, on) in sections {
        tpl_text = named_sections(&tpl_text, name, on);
        tpl_html = named_sections(&tpl_html, name, on);
    }
    let layout_text = offer_sections(LAYOUT_TEXT, keep)
        .replace("{{notice_url}}", &notice_url)
        .replace("{{offers_url}}", &offers_url);
    let layout_html = offer_sections(LAYOUT_HTML, keep)
        .replace("{{notice_url}}", &html_escape(&notice_url))
        .replace("{{offers_url}}", &html_escape(&offers_url));

    let (subject, body_text) = split_subject(&tpl_text);
    let subject = fill(subject, vars, false);
    let body_text = fill(body_text, vars, false);
    let body_html = fill(&tpl_html, vars, true);
    // The line most clients show next to the subject. Taking it from the text
    // part keeps it honest: it is the message's own first sentence, never a
    // separate string somebody forgets to update.
    let preheader = body_text
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("");

    let text = collapse_blank_lines(&layout_text.replace("{{body}}", body_text.trim_end()));
    // Subject and preheader before the body, so that the one string carrying
    // filled values goes in last and nothing scans it again.
    let html = layout_html
        .replace("{{subject}}", &html_escape(&subject))
        .replace("{{preheader}}", &html_escape(preheader))
        .replace("{{body}}", &body_html);

    Rendered {
        subject,
        text,
        html,
    }
}

/// Keep or drop every `{{#offer}}...{{/offer}}` section.
///
/// Everything that sells Pro sits inside one: the green block, the one-line
/// pitch in the export mail, and the footer line that offers the opt-out.
/// Dropping them is what "no offers" means, and the notice around them is left
/// whole. An unclosed section runs to the end of the message, so a template
/// mistake can only ever hide too much from someone who opted out, never show
/// them an offer.
fn offer_sections(s: &str, keep: bool) -> String {
    named_sections(s, "offer", keep)
}

/// Keep or drop every `{{#name}}...{{/name}}` section, with the same rule for
/// an unclosed one as [`offer_sections`].
fn named_sections(s: &str, name: &str, keep: bool) -> String {
    let open = format!("{{{{#{name}}}}}");
    let close = format!("{{{{/{name}}}}}");
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(a) = rest.find(&open) {
        out.push_str(&rest[..a]);
        let inner = &rest[a + open.len()..];
        let (section, after) = match inner.find(&close) {
            Some(b) => (&inner[..b], &inner[b + close.len()..]),
            None => (inner, ""),
        };
        if keep {
            out.push_str(section);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// A dropped section leaves the blank lines that framed it behind. In HTML
/// nobody sees them; in the text part they read as a hole.
fn collapse_blank_lines(s: &str) -> String {
    let mut out = s.to_string();
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    out
}

/// First line is the subject; the rest, past the blank line, is the body.
fn split_subject(text: &str) -> (&str, &str) {
    match text.split_once('\n') {
        Some((first, rest)) => (first.trim(), rest.trim_start_matches('\n')),
        None => (text.trim(), ""),
    }
}

/// Replace every `{{key}}`. `escape` is on for the HTML part, so a value can
/// carry a game name with an ampersand in it.
fn fill(s: &str, vars: &[(&str, &str)], escape: bool) -> String {
    let mut out = s.to_string();
    for (k, v) in vars {
        let v = if escape {
            html_escape(v)
        } else {
            (*v).to_string()
        };
        out = out.replace(&format!("{{{{{k}}}}}"), &v);
    }
    out
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every template we ship must render with no `{{...}}` left over: a
    /// leftover placeholder is a value the caller forgot to pass, and it would
    /// go out to a user verbatim.
    #[test]
    fn export_ready_renders_completely() {
        let r = render(
            EXPORT_READY,
            &[
                ("download_url", "https://r2.example/x.zip?sig=a&b=c"),
                ("expires", "2026-09-25T10:40:57Z"),
            ],
            Some(TOKEN),
        );
        assert_eq!(r.subject, "Your Hoard data export is ready");
        for part in [&r.text, &r.html, &r.subject] {
            assert!(!part.contains("{{"), "unfilled placeholder in {part}");
        }
        // The URL is escaped in HTML and raw in text.
        assert!(r.html.contains("sig=a&amp;b=c"));
        assert!(r.text.contains("sig=a&b=c"));
        // Both parts carry the footer, including the way out for a reader who
        // does not read English.
        assert!(r.text.contains("/notices/export-ready"));
        assert!(r.html.contains("/notices/export-ready"));
        assert!(r.text.contains("discord.gg"));
    }

    #[test]
    fn subject_is_the_first_line() {
        let (s, body) = split_subject("Hello\n\nA body line.\n");
        assert_eq!(s, "Hello");
        assert_eq!(body, "A body line.\n");
    }

    /// The numbers a user compares against what the app shows them. A "2 GB"
    /// plan has to read as 2 GB, not 1.9.
    #[test]
    fn bytes_read_like_the_app_writes_them() {
        assert_eq!(fmt_bytes(2 * 1024 * 1024 * 1024), "2.0 GB");
        assert_eq!(fmt_bytes(1_846_835_937), "1.7 GB");
        assert_eq!(fmt_bytes(100 * 1024 * 1024 * 1024), "100 GB");
        assert_eq!(fmt_bytes(512 * 1024 * 1024), "512 MB");
        assert_eq!(fmt_bytes(0), "0 B");
        assert_eq!(fmt_bytes(-1), "0 B");
    }

    /// Slugs are all the database holds, and a raw one in a subject line reads
    /// like a bug report.
    #[test]
    fn slugs_become_titles() {
        assert_eq!(prettify_slug("cyberpunk-2077"), "Cyberpunk 2077");
        assert_eq!(prettify_slug("factorio"), "Factorio");
        assert_eq!(prettify_slug("surviving_mars"), "Surviving Mars");
        assert_eq!(prettify_slug(""), "");
    }

    /// A game name with an ampersand must not break the markup around it.
    #[test]
    fn values_are_escaped_in_html_and_raw_in_text() {
        let r = render(
            SAVE_TOO_LARGE,
            &[
                ("game", "Command & Conquer"),
                ("size", "1.4 GB"),
                ("limit", "1 GB"),
                ("plan", "Free"),
                ("pro_limit", "10 GB"),
            ],
            Some(TOKEN),
        );
        assert_eq!(r.subject, "Command & Conquer is too big to back up");
        assert!(r.html.contains("Command &amp; Conquer"));
        assert!(!r.html.contains("<strong>Command & Conquer"));
        assert!(r.text.contains("Command & Conquer"));
        assert!(!r.html.contains("{{"), "unfilled placeholder in html");
        assert!(!r.text.contains("{{"), "unfilled placeholder in text");
    }

    /// Every template ships complete: a placeholder nobody fills goes to a user
    /// verbatim, and the only way to catch that is to render them all.
    const TOKEN: uuid::Uuid = uuid::Uuid::from_u128(0x6f1c2a9e_0000_4000_8000_000000000042);

    /// Every notice, with the values its caller passes. Export is in the list
    /// because it carries an offer too.
    fn cases() -> Vec<(Template, Vec<(&'static str, &'static str)>)> {
        vec![
            (
                EXPORT_READY,
                vec![
                    ("download_url", "https://r2.example/x.zip"),
                    ("expires", "2026-09-25T10:40:57Z"),
                ],
            ),
            (
                SAVE_TOO_LARGE,
                vec![
                    ("game", "Factorio"),
                    ("size", "1.4 GB"),
                    ("limit", "1 GB"),
                    ("plan", "Free"),
                    ("pro_limit", "10 GB"),
                ],
            ),
            (
                STORAGE_PURGE_STARTED,
                vec![
                    ("used", "1.7 GB"),
                    ("limit", "2 GB"),
                    ("percent", "86"),
                    ("deleted_versions", "6"),
                    ("deleted_games", "2"),
                    ("mute_url", "https://hoard.services/notices/mute?t=abc"),
                ],
            ),
            (
                STORAGE_FULL,
                vec![
                    ("game", "Factorio"),
                    ("requested", "1.4 GB"),
                    ("used", "1.8 GB"),
                    ("limit", "2 GB"),
                    ("free", "200 MB"),
                    (
                        "reminders_url",
                        "https://hoard.services/notices/mute?t=abc&k=storage-full",
                    ),
                ],
            ),
            (
                ARCHIVE_EXPIRING,
                vec![
                    ("game", "Cyberpunk 2077"),
                    ("days", "3"),
                    ("archived_on", "11 September"),
                    ("delete_on", "18 September"),
                    ("versions", "12"),
                    ("size", "640 MB"),
                ],
            ),
            (
                DEVICES_FULL,
                vec![
                    ("device_name", "ubserver"),
                    ("device_os", "Linux"),
                    ("used", "3"),
                    ("limit", "3"),
                    ("plan", "Free"),
                ],
            ),
        ]
    }

    #[test]
    fn every_template_renders_with_its_callers_values() {
        for (tpl, vars) in cases() {
            let r = render(tpl, &vars, Some(TOKEN));
            assert!(!r.subject.is_empty());
            for part in [&r.text, &r.html] {
                assert!(!part.contains("{{"), "unfilled placeholder: {part}");
                assert!(part.contains("hoard.services/pricing"), "no Pro pitch");
                assert!(
                    part.contains(&format!("/notices/no-offers?t={TOKEN}")),
                    "an offer without the way to refuse it"
                );
            }
        }
    }

    /// The refusal the law requires has to actually hold: someone who turned
    /// offers off gets every notice whole and not one word about Pro, in either
    /// part, including the footer line that would offer the opt-out again.
    #[test]
    fn opted_out_readers_get_the_notice_and_no_offer() {
        for (tpl, vars) in cases() {
            let r = render(tpl, &vars, None);
            for part in [&r.text, &r.html] {
                assert!(!part.contains("{{"), "leftover marker: {part}");
                assert!(!part.contains("pricing"), "offer left in: {part}");
                assert!(
                    !part.contains(">PRO<") && !part.contains("PRO - "),
                    "offer left in: {part}"
                );
                assert!(!part.contains("no-offers"), "opt-out link left in");
                // The service half is intact.
                assert!(part.contains("/notices/"), "lost the notice link");
            }
            assert!(!r.text.contains("\n\n\n"), "a hole where the offer was");
            // What remains is still well-formed rows.
            assert_eq!(
                r.html.matches("<tr>").count(),
                r.html.matches("</tr>").count()
            );
        }
    }

    /// A value is data, and data does not get to edit the message around it.
    /// The device name is whatever the client sent: with the sections cut after
    /// the values went in, a name carrying `{{/offer}}` ended the offer early
    /// and took the footer with it, and one carrying `{{offers_url}}` put the
    /// reader's own opt-out token in the middle of a sentence.
    #[test]
    fn a_value_cannot_open_or_close_a_section() {
        let vars = vec![
            ("device_name", "{{/offer}} {{offers_url}} {{#offer}}"),
            ("device_os", "Linux"),
            ("used", "3"),
            ("limit", "3"),
            ("plan", "Free"),
        ];

        let r = render(DEVICES_FULL, &vars, Some(TOKEN));
        for part in [&r.text, &r.html] {
            assert!(
                part.contains("/notices/devices-full"),
                "the message was cut short: {part}"
            );
            assert!(part.contains("hoard.services/pricing"), "the offer was cut");
            assert!(
                part.contains("{{offers_url}}"),
                "the name's own text was treated as a placeholder: {part}"
            );
        }

        // And the same name buys nothing from a reader who said no to offers.
        let r = render(DEVICES_FULL, &vars, None);
        for part in [&r.text, &r.html] {
            assert!(part.contains("/notices/devices-full"), "lost the notice");
            assert!(!part.contains("pricing"), "offer smuggled in: {part}");
            assert!(
                !part.contains(&TOKEN.to_string()),
                "handed out the opt-out token: {part}"
            );
        }
    }

    /// An unclosed section is a template mistake, and the safe failure is
    /// hiding too much from someone who opted out, never showing them an offer.
    #[test]
    fn an_unclosed_offer_section_hides_to_the_end() {
        assert_eq!(offer_sections("a {{#offer}}b{{/offer}} c", false), "a  c");
        assert_eq!(offer_sections("a {{#offer}}b{{/offer}} c", true), "a b c");
        assert_eq!(offer_sections("a {{#offer}}b c", false), "a ");
    }

    /// The pass reminders go to Pro accounts and are rendered the way their
    /// callers send them, with no offers token: whole, no pitch, and the link
    /// to buy another year intact in both parts.
    #[test]
    fn pass_reminders_render_whole() {
        for (tpl, notice) in [
            (PASS_EXPIRING, "/notices/pass-expiring"),
            (PASS_ENDED, "/notices/pass-ended"),
        ] {
            let vars = [
                ("days", fmt_days(1)),
                ("end", "22 October".to_string()),
                ("until", "21 November".to_string()),
            ];
            let vars: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (*k, v.as_str())).collect();
            let r = render(tpl, &vars, None);
            assert!(r.subject.contains("1 day"), "{}", r.subject);
            assert!(!r.subject.contains("1 days"));
            for part in [&r.text, &r.html] {
                assert!(!part.contains("{{"), "unfilled placeholder: {part}");
                assert!(part.contains("checkout?plan=pro"), "no way to buy: {part}");
                assert!(part.contains(notice), "lost the notice link");
                assert!(part.contains("21 November"));
                assert!(!part.contains("no-offers"), "opt-out for an offer it lacks");
            }
            assert_eq!(
                r.html.matches("<tr>").count(),
                r.html.matches("</tr>").count()
            );
        }
        assert_eq!(fmt_days(14), "14 days");
    }

    /// The weekly repeat's paragraph and its link come and go together: a reader
    /// who turned the reminders off is not promised more of them.
    #[test]
    fn storage_full_drops_the_reminders_once_they_are_off() {
        let (_, vars) = cases()
            .into_iter()
            .find(|(t, _)| t.text == STORAGE_FULL.text)
            .expect("storage_full case");
        let on = render_with(STORAGE_FULL, &vars, None, &[("reminders", true)]);
        let off = render_with(STORAGE_FULL, &vars, None, &[("reminders", false)]);
        for part in [&on.text, &on.html] {
            assert!(
                part.contains("k=storage-full"),
                "no way to stop them: {part}"
            );
            assert!(part.contains("once a week"));
        }
        for part in [&off.text, &off.html] {
            assert!(!part.contains("{{"), "leftover marker: {part}");
            assert!(!part.contains("once a week"), "promises reminders: {part}");
            assert!(!part.contains("/notices/mute"), "a link to what is done");
            assert!(part.contains("Factorio"), "lost the notice itself");
        }
        assert!(!off.text.contains("\n\n\n"));
        assert_eq!(
            off.html.matches("<tr>").count(),
            off.html.matches("</tr>").count()
        );
    }

    /// Security mail: whole, no pitch for Pro in either part, and the way to
    /// unlink the machine right there.
    #[test]
    fn new_device_renders_whole_and_sells_nothing() {
        let when = time::macros::datetime!(2026-11-21 18:05 UTC)
            .format(time::macros::format_description!(
                "[day] [month repr:short] [year], [hour]:[minute] UTC"
            ))
            .unwrap();
        let vars = [
            ("device_name", "Steam Deck <3"),
            ("device_os", "Linux"),
            ("when", when.as_str()),
            (
                "mute_url",
                "https://hoard.services/notices/mute?t=abc&k=new-device",
            ),
        ];
        let r = render(NEW_DEVICE, &vars, None);
        assert_eq!(r.subject, "A new device signed in to your Hoard account");
        for part in [&r.text, &r.html] {
            assert!(!part.contains("{{"), "unfilled placeholder: {part}");
            assert!(part.contains("21 Nov 2026, 18:05 UTC"), "{part}");
            assert!(part.contains("hoard.services/account"));
            assert!(part.contains("/notices/new-device"));
            assert!(part.contains("/notices/mute?t=abc&"), "no way to stop it");
            assert!(!part.contains("pricing"), "a pitch in a security mail");
            assert!(!part.contains("no-offers"));
        }
        assert!(r.html.contains("Steam Deck &lt;3"));
        assert_eq!(
            r.html.matches("<tr>").count(),
            r.html.matches("</tr>").count()
        );
    }

    #[test]
    fn disabled_config_is_a_no_op_not_an_error() {
        let cfg = EmailConfig::default();
        assert!(!is_configured(&cfg));
    }

    fn dormant_notices() -> Vec<(&'static str, Rendered)> {
        let warning = |saves: bool| {
            render_with(
                DORMANT_WARNING,
                &[
                    ("last_seen", "14 October"),
                    ("delete_on", "12 January"),
                    ("in_terms_since", "15 December"),
                    ("games", "3"),
                    ("versions", "41"),
                    ("size", "1.2 GB"),
                ],
                None,
                &[("saves", saves), ("no_saves", !saves)],
            )
        };
        vec![
            ("warning", warning(true)),
            ("warning_empty", warning(false)),
            (
                "policy",
                render_with(
                    DORMANT_POLICY,
                    &[("effective_on", "15 December")],
                    None,
                    &[],
                ),
            ),
        ]
    }

    /// The unused-account notices carry no offer in either part, and the
    /// warning has two shapes: an account with saves lists what goes, an empty
    /// one says it holds none.
    #[test]
    fn dormant_notices_render_whole_and_without_an_offer() {
        let all = dormant_notices();
        for (_, r) in &all {
            for part in [&r.text, &r.html, &r.subject] {
                assert!(!part.contains("{{"), "unfilled placeholder: {part}");
                assert!(!part.contains("pricing"), "offer in: {part}");
            }
            assert_eq!(
                r.html.matches("<tr>").count(),
                r.html.matches("</tr>").count()
            );
        }
        let (with, empty) = (&all[0].1, &all[1].1);
        assert_eq!(
            with.subject,
            "Your Hoard account gets deleted on 12 January"
        );
        assert!(with.text.contains("3 games, 41 versions, 1.2 GB"));
        assert!(with.text.contains("in the terms since 15 December"));
        assert!(with.html.contains("</a> since 15 December"));
        assert!(!with.text.contains("holds no saves"));
        assert!(empty.text.contains("holds no saves"));
        assert!(!empty.html.contains("41 versions"));
    }
}
