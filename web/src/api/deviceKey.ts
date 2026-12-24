// The device key and its proofs (BST-5; ADR 0034; RFC 9449). Each Environment
// gets its own ECDSA P-256 key pair, made here with `extractable: false`, kept
// in the `keys` store (`store/environments.ts`). Every request to it carries a
// `DPoP` header: a compact ES256 JWS whose header is `typ: dpop+jwt`,
// `alg: ES256` and the public `jwk`, and whose claims are `htm` (the method),
// `htu` (the Environment's address and the path, no query), `iat` (seconds)
// and a `jti` never used before (16 random bytes).

import type { DeviceJwk } from "../generated/DeviceJwk";
import type { KeyRow } from "../store/environments";

/** The algorithm of every device key. */
const ECDSA_P256: EcKeyGenParams = { name: "ECDSA", namedCurve: "P-256" };

/** A new device key pair: the private half non-extractable. */
export async function createDeviceKey(): Promise<{
  privateKey: CryptoKey;
  publicJwk: DeviceJwk;
}> {
  const pair = await crypto.subtle.generateKey(ECDSA_P256, false, ["sign", "verify"]);
  const jwk = await crypto.subtle.exportKey("jwk", pair.publicKey);
  if (jwk.x === undefined || jwk.y === undefined) {
    throw new Error("the device key's public half has no coordinates");
  }
  return {
    privateKey: pair.privateKey,
    publicJwk: { kty: "EC", crv: "P-256", x: jwk.x, y: jwk.y },
  };
}

/** Asks the browser to keep this site's storage (at the first pairing, BST-5). */
export async function askPersistence(): Promise<void> {
  try {
    await navigator.storage?.persist?.();
  } catch {
    // Refused or unsupported: the keys stay, at the browser's discretion.
  }
}

/** The RFC 7638 thumbprint of `jwk`: the device id an Environment knows the key by. */
export async function thumbprint(jwk: DeviceJwk): Promise<string> {
  const canonical = `{"crv":"P-256","kty":"EC","x":"${jwk.x}","y":"${jwk.y}"}`;
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(canonical));
  return base64url(new Uint8Array(digest));
}

/** A DPoP proof for `htm` on `htu`, signed by `key`, with a fresh `jti`. */
export async function proof(key: KeyRow, htm: string, htu: string): Promise<string> {
  const header = { typ: "dpop+jwt", alg: "ES256", jwk: key.publicJwk };
  const claims = {
    htm,
    htu,
    iat: Math.floor(Date.now() / 1000),
    jti: base64url(crypto.getRandomValues(new Uint8Array(16))),
  };
  const input = `${base64urlText(JSON.stringify(header))}.${base64urlText(JSON.stringify(claims))}`;
  // WebCrypto's ECDSA signature is r ‖ s, 64 bytes: JWS's ES256 form as is.
  const signature = await crypto.subtle.sign(
    { name: "ECDSA", hash: "SHA-256" },
    key.privateKey,
    new TextEncoder().encode(input),
  );
  return `${input}.${base64url(new Uint8Array(signature))}`;
}

/** Bytes as base64url, no padding. */
function base64url(bytes: Uint8Array): string {
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

/** UTF-8 text as base64url, no padding. */
function base64urlText(text: string): string {
  return base64url(new TextEncoder().encode(text));
}
