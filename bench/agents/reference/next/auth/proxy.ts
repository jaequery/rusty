import { NextResponse, type NextRequest } from "next/server";
import { NAME, verify } from "@/lib/session";

/** Before rendering: a page has often sent its status by the time it calls `redirect()`. */
export function proxy(request: NextRequest) {
  if (!verify(request.cookies.get(NAME)?.value)) return NextResponse.redirect(new URL("/login", request.url));
}

export const config = { matcher: "/dashboard" };
