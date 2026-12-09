// Small helpers: random values, hashes, JSON in and out.

const enc = new TextEncoder();

export function hex(bytes: ArrayBuffer | Uint8Array): string {
	const b = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
	let s = "";
	for (const x of b) s += x.toString(16).padStart(2, "0");
	return s;
}

export function randomHex(nBytes: number): string {
	const b = new Uint8Array(nBytes);
	crypto.getRandomValues(b);
	return hex(b);
}

/** A secret handed to a device: 32 random bytes, in letters that pass through a header. */
export function randomToken(): string {
	const b = new Uint8Array(32);
	crypto.getRandomValues(b);
	let s = "";
	for (const x of b) s += String.fromCharCode(x);
	return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

/** Eight digits, each value equally likely. */
export function randomCode(): string {
	const buf = new Uint32Array(1);
	const limit = 4_200_000_000; // a multiple of 100,000,000 that fits in 32 bits
	for (;;) {
		crypto.getRandomValues(buf);
		const v = buf[0] as number;
		if (v < limit) return String(v % 100_000_000).padStart(8, "0");
	}
}

export async function sha256Hex(text: string): Promise<string> {
	return hex(await crypto.subtle.digest("SHA-256", enc.encode(text)));
}

export async function hmacHex(key: string, text: string): Promise<string> {
	const k = await crypto.subtle.importKey("raw", enc.encode(key), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
	return hex(await crypto.subtle.sign("HMAC", k, enc.encode(text)));
}

/** Compares two strings without stopping at the first difference. */
export function sameText(a: string, b: string): boolean {
	if (a.length !== b.length) return false;
	let diff = 0;
	for (let i = 0; i < a.length; i++) diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
	return diff === 0;
}

/** A setting that is a whole number, or the default when it is missing or not one. */
export function intVar(value: string | undefined, fallback: number): number {
	if (value === undefined || !/^\d{1,15}$/.test(value.trim())) return fallback;
	return Number(value.trim());
}

/** An answer the caller is meant to see: a status, a short code the app keys on, a plain sentence. */
export class HttpError extends Error {
	constructor(
		readonly status: number,
		readonly code: string,
		message: string,
		readonly extra: Record<string, unknown> = {},
	) {
		super(message);
	}
}

export function json(body: unknown, status = 200, headers: Record<string, string> = {}): Response {
	return new Response(JSON.stringify(body), {
		status,
		headers: { "content-type": "application/json; charset=utf-8", "cache-control": "no-store", ...headers },
	});
}

/** Reads a request's body as text, refusing more than `maxBytes`. */
export async function readText(request: Request, maxBytes: number): Promise<string> {
	const tooLarge = () => new HttpError(413, "too_large", "The request is too large.");
	const declared = request.headers.get("content-length");
	if (declared !== null && /^\d+$/.test(declared) && Number(declared) > maxBytes) throw tooLarge();
	if (!request.body) return "";
	const reader = request.body.getReader();
	const chunks: Uint8Array[] = [];
	let total = 0;
	for (;;) {
		const { done, value } = await reader.read();
		if (done) break;
		total += value.byteLength;
		if (total > maxBytes) {
			await reader.cancel();
			throw tooLarge();
		}
		chunks.push(value);
	}
	const all = new Uint8Array(total);
	let at = 0;
	for (const c of chunks) {
		all.set(c, at);
		at += c.byteLength;
	}
	return new TextDecoder().decode(all);
}

export async function readJson(request: Request, maxBytes = 8192): Promise<Record<string, unknown>> {
	const bad = () => new HttpError(400, "bad_request", "The request was not understood.");
	const text = await readText(request, maxBytes);
	let v: unknown;
	try {
		v = JSON.parse(text);
	} catch {
		throw bad();
	}
	if (typeof v !== "object" || v === null || Array.isArray(v)) throw bad();
	return v as Record<string, unknown>;
}
