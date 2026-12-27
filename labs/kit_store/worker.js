// zynk-kits: mints and checks Zynkbot kit codes.
//
// A Cloudflare Worker (free tier). Bindings:
//   env.CODES                 Workers KV namespace
//   env.STRIPE_WEBHOOK_SECRET the signing secret of the Stripe webhook endpoint
//
// Routes:
//   POST /webhook                   Stripe sends checkout.session.completed here
//   GET  /code?session_id=cs_...    the thanks page fetches the code for a session
//   POST /redeem  {code, kit}       the app checks a code and counts one install
//   anything else                   404
//
// KV keys:
//   code:<sha256 hex of the canonical code>  -> {kit, session, issued, redeemed, max}
//   session:<checkout session id>            -> the code
//
// Nothing personal is stored or logged. No code is ever logged.

const SITE_ORIGINS = ["https://containai.ai", "https://www.containai.ai"];
const DEFAULT_KIT = "kitchen";
const MAX_INSTALLS = 5;
const CODE_BODY_LENGTH = 12;
const WEBHOOK_TOLERANCE_SECONDS = 300;
const FAILURE_DELAY_MS = 1000;

// Crockford base32 letters, minus the ones people misread: 0, O, 1, I, L, U.
const ALPHABET = "23456789ABCDEFGHJKMNPQRSTVWXYZ";

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const path = url.pathname.replace(/\/+$/, "") || "/";
    const method = request.method.toUpperCase();

    if (method === "OPTIONS") {
      return preflight(request, path);
    }
    if (path === "/webhook" && method === "POST") {
      return handleWebhook(request, env);
    }
    if (path === "/code" && method === "GET") {
      return handleCode(request, env, url);
    }
    if (path === "/redeem" && method === "POST") {
      return handleRedeem(request, env);
    }
    return json({ error: "not found" }, 404);
  },
};

// ---------------------------------------------------------------- webhook

async function handleWebhook(request, env) {
  const body = await request.text();
  const signature = request.headers.get("stripe-signature") || "";
  const ok = await verifyStripeSignature(body, signature, env.STRIPE_WEBHOOK_SECRET);
  if (!ok) {
    return json({ error: "bad signature" }, 400);
  }

  let event;
  try {
    event = JSON.parse(body);
  } catch {
    return json({ error: "bad json" }, 400);
  }

  const type = event && event.type;
  if (type !== "checkout.session.completed" && type !== "checkout.session.async_payment_succeeded") {
    return json({ received: true }, 200);
  }

  const session = event.data && event.data.object;
  if (!session || typeof session.id !== "string" || !session.id.startsWith("cs_")) {
    return json({ received: true }, 200);
  }
  // A completed session with a delayed payment method is not paid yet; the
  // async_payment_succeeded event arrives later and mints the code then.
  if (session.payment_status && session.payment_status !== "paid" && session.payment_status !== "no_payment_required") {
    return json({ received: true }, 200);
  }

  const sessionKey = "session:" + session.id;
  const existing = await env.CODES.get(sessionKey);
  if (existing) {
    return json({ received: true }, 200);
  }

  const kit = kitId((session.metadata && session.metadata.kit) || DEFAULT_KIT);
  const code = mintCode(kit);
  const record = {
    kit,
    session: session.id,
    issued: new Date().toISOString(),
    redeemed: 0,
    max: MAX_INSTALLS,
  };
  await env.CODES.put("code:" + (await sha256Hex(code)), JSON.stringify(record));
  await env.CODES.put(sessionKey, code);
  return json({ received: true }, 200);
}

// Stripe-Signature: t=<unix seconds>,v1=<hex hmac>[,v1=<hex hmac>]
// Signed payload is "<t>.<raw body>" with HMAC-SHA256 over the endpoint secret.
async function verifyStripeSignature(body, header, secret) {
  if (!secret || !header) return false;
  let timestamp = null;
  const candidates = [];
  for (const part of header.split(",")) {
    const i = part.indexOf("=");
    if (i < 0) continue;
    const k = part.slice(0, i).trim();
    const v = part.slice(i + 1).trim();
    if (k === "t") timestamp = v;
    else if (k === "v1") candidates.push(v);
  }
  if (!timestamp || !/^\d+$/.test(timestamp) || candidates.length === 0) return false;

  const age = Math.abs(Math.floor(Date.now() / 1000) - Number(timestamp));
  if (age > WEBHOOK_TOLERANCE_SECONDS) return false;

  const key = await crypto.subtle.importKey(
    "raw",
    new TextEncoder().encode(secret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const mac = await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(timestamp + "." + body));
  const expected = toHex(new Uint8Array(mac));

  let matched = false;
  for (const candidate of candidates) {
    if (constantTimeEqual(candidate.toLowerCase(), expected)) matched = true;
  }
  return matched;
}

function constantTimeEqual(a, b) {
  if (typeof a !== "string" || typeof b !== "string") return false;
  const bufA = new TextEncoder().encode(a);
  const bufB = new TextEncoder().encode(b);
  if (bufA.length !== bufB.length) return false;
  let diff = 0;
  for (let i = 0; i < bufA.length; i++) diff |= bufA[i] ^ bufB[i];
  return diff === 0;
}

// ------------------------------------------------------------------- code

async function handleCode(request, env, url) {
  const headers = corsHeaders(request, SITE_ORIGINS);
  const sessionId = url.searchParams.get("session_id") || "";
  if (!isSessionId(sessionId)) {
    return json({ error: "bad session id" }, 400, headers);
  }
  const code = await env.CODES.get("session:" + sessionId);
  if (!code) {
    return json({ error: "not yet" }, 404, headers);
  }
  return json({ code }, 200, headers);
}

// ----------------------------------------------------------------- redeem

async function handleRedeem(request, env) {
  const headers = corsHeaders(request, null);
  const result = await redeem(request, env);
  if (!result.ok) {
    await new Promise((resolve) => setTimeout(resolve, FAILURE_DELAY_MS));
  }
  return json(result, 200, headers);
}

async function redeem(request, env) {
  let body;
  try {
    body = await request.json();
  } catch {
    return { ok: false, error: "unknown code" };
  }
  if (!body || typeof body.code !== "string" || typeof body.kit !== "string") {
    return { ok: false, error: "unknown code" };
  }
  const kit = kitId(body.kit);
  const canonical = canonicalCode(body.code, kit);
  if (!canonical) {
    return { ok: false, error: "unknown code" };
  }

  const key = "code:" + (await sha256Hex(canonical));
  const raw = await env.CODES.get(key);
  if (!raw) {
    return { ok: false, error: "unknown code" };
  }
  let record;
  try {
    record = JSON.parse(raw);
  } catch {
    return { ok: false, error: "unknown code" };
  }
  if (record.kit !== kit) {
    return { ok: false, error: "unknown code" };
  }
  const max = Number.isInteger(record.max) ? record.max : MAX_INSTALLS;
  const redeemed = Number.isInteger(record.redeemed) ? record.redeemed : 0;
  if (redeemed >= max) {
    return { ok: false, error: "used up" };
  }
  record.redeemed = redeemed + 1;
  await env.CODES.put(key, JSON.stringify(record));
  return { ok: true, kit };
}

// ------------------------------------------------------------------ codes

// A kit id is a short lowercase word; anything else falls back to the default.
function kitId(value) {
  const s = String(value || "").trim().toLowerCase();
  return /^[a-z][a-z0-9]{0,23}$/.test(s) ? s : DEFAULT_KIT;
}

// KITCHEN-XXXX-XXXX-XXXX
function mintCode(kit) {
  const chars = [];
  const bytes = new Uint8Array(CODE_BODY_LENGTH * 2);
  while (chars.length < CODE_BODY_LENGTH) {
    crypto.getRandomValues(bytes);
    for (const b of bytes) {
      // Rejection sampling keeps every letter equally likely (256 is not a multiple of 30).
      if (b >= 240) continue;
      chars.push(ALPHABET[b % ALPHABET.length]);
      if (chars.length === CODE_BODY_LENGTH) break;
    }
  }
  return formatCode(kit.toUpperCase(), chars.join(""));
}

function formatCode(prefix, body) {
  return prefix + "-" + body.slice(0, 4) + "-" + body.slice(4, 8) + "-" + body.slice(8, 12);
}

// What the user typed -> the canonical form, or null if it cannot be a code.
// Upper-cases, drops spaces and hyphens, accepts the 12 letters with or without
// the kit prefix, and re-hyphenates.
function canonicalCode(typed, kit) {
  const stripped = String(typed).toUpperCase().replace(/[^A-Z0-9]/g, "");
  if (stripped.length < CODE_BODY_LENGTH || stripped.length > 40) return null;
  const body = stripped.slice(-CODE_BODY_LENGTH);
  const prefix = stripped.length === CODE_BODY_LENGTH ? kit.toUpperCase() : stripped.slice(0, -CODE_BODY_LENGTH);
  if (prefix !== kit.toUpperCase()) return null;
  for (const c of body) {
    if (!ALPHABET.includes(c)) return null;
  }
  return formatCode(prefix, body);
}

// ---------------------------------------------------------------- helpers

function isSessionId(s) {
  return typeof s === "string" && /^cs_[A-Za-z0-9_]{8,200}$/.test(s);
}

async function sha256Hex(text) {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return toHex(new Uint8Array(digest));
}

function toHex(bytes) {
  let out = "";
  for (const b of bytes) out += b.toString(16).padStart(2, "0");
  return out;
}

// allowed: a list of origins, or null for any origin.
function corsHeaders(request, allowed) {
  const origin = request.headers.get("origin") || "";
  const h = {
    "access-control-allow-methods": "GET, POST, OPTIONS",
    "access-control-allow-headers": "content-type",
    "access-control-max-age": "86400",
  };
  if (allowed === null) {
    h["access-control-allow-origin"] = "*";
  } else if (allowed.includes(origin)) {
    h["access-control-allow-origin"] = origin;
    h["vary"] = "origin";
  }
  return h;
}

function preflight(request, path) {
  if (path === "/code") return new Response(null, { status: 204, headers: corsHeaders(request, SITE_ORIGINS) });
  if (path === "/redeem") return new Response(null, { status: 204, headers: corsHeaders(request, null) });
  return new Response(null, { status: 404 });
}

function json(obj, status, extra) {
  const headers = Object.assign(
    { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" },
    extra || {},
  );
  return new Response(JSON.stringify(obj), { status, headers });
}
