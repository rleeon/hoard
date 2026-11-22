// Relay into Hoard One's blob bucket for clients that can't open a connection
// to R2's S3 endpoint (some ISPs stop routing its two anycast addresses for
// hours while the rest of Cloudflare works). The client only switches the
// origin of a presigned URL to this Worker, and only after a direct connect
// has failed; see crates/hoard-agent/src/api/storage_relay.rs.
//
// Two jobs:
//
// - GET, HEAD and PUT are forwarded as they are. R2 checks the presigned
//   signature exactly as if the request had come straight, so this Worker
//   authorises nothing on its own.
// - A PUT bigger than Cloudflare's 100 MB request limit arrives in parts
//   (`?relay-mpu=create|part|complete|abort` on top of the presigned query).
//   R2 can't check those, so the Worker verifies the presigned PUT's SigV4
//   signature itself and assembles the object with the bucket binding.

interface R2MultipartUpload {
  uploadPart(partNumber: number, value: ReadableStream): Promise<{ partNumber: number; etag: string }>;
  complete(parts: { partNumber: number; etag: string }[]): Promise<unknown>;
  abort(): Promise<void>;
}

interface R2Bucket {
  head(key: string): Promise<unknown | null>;
  createMultipartUpload(key: string): Promise<{ uploadId: string }>;
  resumeMultipartUpload(key: string, uploadId: string): R2MultipartUpload;
}

declare const FixedLengthStream: {
  new (length: number): { readable: ReadableStream; writable: WritableStream };
};

interface Env {
  R2_ORIGIN: string;
  // JSON: { "<access key id>": "<secret access key>", ... }. A bucket can
  // have keys of its own in `R2_SIGNING_KEYS_<BINDING>`, and then only those
  // sign for it.
  R2_SIGNING_KEYS: string;
  [binding: string]: unknown;
}

const FORWARD_REQUEST = new Set([
  "content-length",
  "content-type",
  "content-md5",
  "if-match",
  "if-none-match",
  "if-modified-since",
  "if-unmodified-since",
  "range",
]);

const FORWARD_RESPONSE = new Set([
  "accept-ranges",
  "cache-control",
  "content-length",
  "content-range",
  "content-type",
  "etag",
  "last-modified",
]);

const MAX_PARTS = 10_000;

export default {
  async fetch(req: Request, env: Env): Promise<Response> {
    const url = new URL(req.url);
    const target = parsePath(url.pathname);
    if (!target) return text(400, "expected /<bucket>/<key>");
    const binding = target.bucket.toUpperCase().replace(/-/g, "_");
    const bucket = env[binding] as R2Bucket | undefined;
    if (!bucket) return text(404, "unknown bucket");

    const op = url.searchParams.get("relay-mpu");
    try {
      return op === null
        ? await forward(req, env, url)
        : await multipart(req, env, url, op, binding, bucket, target.key);
    } catch (e) {
      return text(502, `relay: ${e instanceof Error ? e.message : String(e)}`);
    }
  },
};

function parsePath(path: string): { bucket: string; key: string } | null {
  const m = /^\/([a-z0-9][a-z0-9-]{1,62})\/(.+)$/.exec(path);
  if (!m) return null;
  return { bucket: m[1], key: decodeURIComponent(m[2]) };
}

function text(status: number, body: string): Response {
  return new Response(body, { status, headers: { "content-type": "text/plain" } });
}

function json(body: unknown): Response {
  return new Response(JSON.stringify(body), { headers: { "content-type": "application/json" } });
}

// The bucket wants a length up front; the incoming stream has one, but only
// a FixedLengthStream carries it into a subrequest or the binding. A client
// that stops short errors the stream, so nothing partial is ever stored.
function fixedBody(req: Request): ReadableStream | null {
  const len = Number(req.headers.get("content-length"));
  if (!req.body || !Number.isSafeInteger(len) || len < 0) return null;
  const { readable, writable } = new FixedLengthStream(len);
  req.body.pipeTo(writable).catch(() => {});
  return readable;
}

// ---- plain relay

async function forward(req: Request, env: Env, url: URL): Promise<Response> {
  if (!["GET", "HEAD", "PUT"].includes(req.method)) return text(405, "method not relayed");
  const headers = new Headers();
  for (const [name, value] of req.headers) {
    if (FORWARD_REQUEST.has(name) || name.startsWith("x-amz-")) headers.set(name, value);
  }
  let body: ReadableStream | null = null;
  if (req.method === "PUT") {
    body = fixedBody(req);
    if (!body) return text(411, "content-length required");
  }
  const upstream = await fetch(env.R2_ORIGIN + url.pathname + url.search, {
    method: req.method,
    headers,
    body,
  });
  const out = new Headers();
  for (const [name, value] of upstream.headers) {
    if (FORWARD_RESPONSE.has(name) || name.startsWith("x-amz-")) out.set(name, value);
  }
  return new Response(upstream.body, { status: upstream.status, headers: out });
}

// ---- multipart

async function multipart(
  req: Request,
  env: Env,
  url: URL,
  op: string,
  binding: string,
  bucket: R2Bucket,
  key: string,
): Promise<Response> {
  const expected: Record<string, string> = {
    create: "POST",
    part: "PUT",
    complete: "POST",
    abort: "DELETE",
  };
  if (expected[op] === undefined) return text(400, "unknown relay-mpu operation");
  if (req.method !== expected[op]) return text(405, `${op} takes ${expected[op]}`);

  const signed = new URLSearchParams(url.search);
  const uploadId = signed.get("uploadId") ?? "";
  const partNumber = Number(signed.get("partNumber"));
  for (const k of ["relay-mpu", "uploadId", "partNumber"]) signed.delete(k);

  // Expiry only gates the start: a slow link may still be sending parts after
  // the link's hour is up, and a direct PUT is never cut off mid-body either.
  const check = await verifyPresignedPut(
    env,
    binding,
    url.pathname,
    signed,
    req.headers,
    op === "create",
  );
  if (check.error) return text(403, check.error);
  const conditional = check.signedHeaders.includes("if-none-match");

  if (op === "create") {
    if (conditional && (await bucket.head(key))) return text(412, "already stored");
    const mpu = await bucket.createMultipartUpload(key);
    return json({ uploadId: mpu.uploadId });
  }

  if (!uploadId) return text(400, "uploadId required");
  const mpu = bucket.resumeMultipartUpload(key, uploadId);

  if (op === "part") {
    if (!Number.isInteger(partNumber) || partNumber < 1 || partNumber > MAX_PARTS) {
      return text(400, "bad partNumber");
    }
    const body = fixedBody(req);
    if (!body) return text(411, "content-length required");
    const part = await mpu.uploadPart(partNumber, body);
    return json({ etag: part.etag });
  }

  if (op === "complete") {
    const { parts } = (await req.json()) as { parts?: { partNumber: number; etag: string }[] };
    if (!Array.isArray(parts) || parts.length === 0 || parts.length > MAX_PARTS) {
      return text(400, "parts required");
    }
    if (conditional && (await bucket.head(key))) {
      await mpu.abort();
      return text(412, "already stored");
    }
    await mpu.complete(parts.map((p) => ({ partNumber: Number(p.partNumber), etag: String(p.etag) })));
    return json({ ok: true });
  }

  await mpu.abort();
  return new Response(null, { status: 204 });
}

// ---- SigV4, for presigned query-string signatures with an unsigned payload

const encoder = new TextEncoder();

function uriEncode(s: string): string {
  return encodeURIComponent(s).replace(
    /[!'()*]/g,
    (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase(),
  );
}

function hex(buf: ArrayBuffer): string {
  return [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

async function hmac(key: ArrayBuffer | Uint8Array, data: string): Promise<ArrayBuffer> {
  const k = await crypto.subtle.importKey("raw", key, { name: "HMAC", hash: "SHA-256" }, false, [
    "sign",
  ]);
  return crypto.subtle.sign("HMAC", k, encoder.encode(data));
}

function sameString(a: string, b: string): boolean {
  if (a.length !== b.length) return false;
  let diff = 0;
  for (let i = 0; i < a.length; i++) diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return diff === 0;
}

function parseAmzDate(s: string): number {
  const m = /^(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})Z$/.exec(s);
  if (!m) return NaN;
  return Date.UTC(+m[1], +m[2] - 1, +m[3], +m[4], +m[5], +m[6]);
}

async function verifyPresignedPut(
  env: Env,
  binding: string,
  path: string,
  query: URLSearchParams,
  headers: Headers,
  checkExpiry: boolean,
): Promise<{ error?: string; signedHeaders: string[] }> {
  const fail = (error: string) => ({ error, signedHeaders: [] });

  if (query.get("X-Amz-Algorithm") !== "AWS4-HMAC-SHA256") return fail("not a SigV4 link");
  const credential = (query.get("X-Amz-Credential") ?? "").split("/");
  const amzDate = query.get("X-Amz-Date") ?? "";
  const expires = Number(query.get("X-Amz-Expires"));
  const signedHeaders = (query.get("X-Amz-SignedHeaders") ?? "").split(";").filter(Boolean);
  const signature = query.get("X-Amz-Signature") ?? "";
  if (credential.length !== 5 || credential[3] !== "s3" || credential[4] !== "aws4_request") {
    return fail("bad credential scope");
  }
  if (!signedHeaders.includes("host")) return fail("host not signed");

  // R2 holds a token to the buckets it was limited to, but the binding the
  // parts are written with reaches every bucket. So a bucket with keys of its
  // own (staging's token only covers `hoard-staging`) takes only those, and
  // its key never signs for another bucket.
  const own = env[`R2_SIGNING_KEYS_${binding}`];
  let keys: Record<string, string>;
  try {
    keys = JSON.parse(typeof own === "string" ? own : (env.R2_SIGNING_KEYS ?? "{}"));
  } catch {
    return fail("relay misconfigured");
  }
  const secret = keys[credential[0]];
  if (!secret) return fail("unknown access key");

  if (checkExpiry) {
    const signedAt = parseAmzDate(amzDate);
    if (!Number.isFinite(signedAt) || !Number.isFinite(expires)) return fail("bad date");
    if (Date.now() > signedAt + expires * 1000) return fail("link expired");
  }

  const canonicalQuery = [...query]
    .filter(([k]) => k !== "X-Amz-Signature")
    .map(([k, v]) => [uriEncode(k), uriEncode(v)])
    .sort(([ak, av], [bk, bv]) => (ak < bk ? -1 : ak > bk ? 1 : av < bv ? -1 : av > bv ? 1 : 0))
    .map(([k, v]) => `${k}=${v}`)
    .join("&");
  // Signed as the bucket's own host: that is where the link was meant to go.
  const host = new URL(env.R2_ORIGIN).host;
  const canonicalHeaders = signedHeaders
    .map((h) => {
      const value = h === "host" ? host : (headers.get(h) ?? "").trim().replace(/\s+/g, " ");
      return `${h}:${value}\n`;
    })
    .join("");
  const canonicalRequest = [
    "PUT",
    path,
    canonicalQuery,
    canonicalHeaders,
    signedHeaders.join(";"),
    "UNSIGNED-PAYLOAD",
  ].join("\n");

  const scope = credential.slice(1).join("/");
  const digest = hex(await crypto.subtle.digest("SHA-256", encoder.encode(canonicalRequest)));
  const stringToSign = ["AWS4-HMAC-SHA256", amzDate, scope, digest].join("\n");
  let k = await hmac(encoder.encode("AWS4" + secret), credential[1]);
  k = await hmac(k, credential[2]);
  k = await hmac(k, credential[3]);
  k = await hmac(k, credential[4]);
  const expected = hex(await hmac(k, stringToSign));

  return sameString(expected, signature.toLowerCase())
    ? { signedHeaders }
    : fail("signature does not match");
}
