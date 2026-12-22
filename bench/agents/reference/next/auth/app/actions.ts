"use server";

import { redirect } from "next/navigation";
import { signIn, signOut } from "@/lib/session";

export async function login(_: string, form: FormData): Promise<string> {
  if (form.get("email") !== "ada@example.com" || form.get("password") !== "correct-horse-battery") return "Invalid email or password";
  await signIn("ada@example.com");
  redirect("/dashboard");
}

export async function logout() {
  await signOut();
  redirect("/login");
}
