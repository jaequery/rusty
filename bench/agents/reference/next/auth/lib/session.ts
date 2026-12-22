import { createHmac, timingSafeEqual } from "node:crypto";
import { cookies } from "next/headers";

const NAME = "session";
const sign = (value: string) => createHmac("sha256", process.env.SESSION_SECRET!).update(value).digest("base64url");

export async function signIn(email: string) {
  const value = Buffer.from(email).toString("base64url");
  // `secure` is left out: the app is served over plain http on localhost.
  (await cookies()).set(NAME, `${value}.${sign(value)}`, { httpOnly: true, sameSite: "lax", path: "/" });
}

export async function signOut() {
  (await cookies()).delete(NAME);
}

export async function user(): Promise<string | null> {
  const [value, signature] = ((await cookies()).get(NAME)?.value ?? "").split(".");
  if (!value || !signature) return null;
  const [given, expected] = [Buffer.from(signature), Buffer.from(sign(value))];
  if (given.length !== expected.length || !timingSafeEqual(given, expected)) return null;
  return Buffer.from(value, "base64url").toString();
}
