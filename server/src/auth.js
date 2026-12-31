import { fromHex, sha256 } from "./hash.js";

const verified = async (publicKey, signature, message) => {
  try {
    const key = await crypto.subtle.importKey("raw", publicKey, { name: "Ed25519" }, false, ["verify"]);
    return await crypto.subtle.verify("Ed25519", key, signature, new TextEncoder().encode(message));
  } catch {
    return false;
  }
};

export const authenticate = async (request, body, now) => {
  const tolerance = 600;
  const publicKey = request.headers.get("X-Animemoria-PubKey") ?? "";
  const timestamp = request.headers.get("X-Animemoria-Timestamp") ?? "";
  const signature = request.headers.get("X-Animemoria-Signature") ?? "";
  const shaped =
    /^[0-9a-f]{64}$/.test(publicKey) && /^[0-9]{1,12}$/.test(timestamp) && /^[0-9a-f]{128}$/.test(signature);
  if (!shaped || Math.abs(Math.floor(now / 1000) - Number(timestamp)) > tolerance) return undefined;
  const { pathname } = new URL(request.url);
  const message = `${request.method}\n${pathname}\n${timestamp}\n${await sha256(body)}`;
  const bytes = fromHex(publicKey);
  if (!(await verified(bytes, fromHex(signature), message))) return undefined;
  return sha256(bytes);
};
