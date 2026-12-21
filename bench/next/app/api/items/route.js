// `GET /api/items`: the 100 rows as JSON, read on every request.
import { list } from "../../../lib/db.js";

export const dynamic = "force-dynamic";

export function GET() {
  return Response.json(list());
}
