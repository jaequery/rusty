import { NextResponse, type NextRequest } from "next/server";
import { find } from "@/lib/items";

/** A page has already sent status 200 by the time it calls `notFound()`. */
export function proxy(request: NextRequest) {
  const id = request.nextUrl.pathname.split("/")[2];
  if (!find(id)) return new NextResponse("Item not found", { status: 404 });
}

export const config = { matcher: "/items/:id/edit" };
