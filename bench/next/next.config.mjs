/** Production defaults, plus `standalone` output: one `node server.js` process, the
 *  shape Next.js documents for self-hosting. The roots pin tracing to this folder (the
 *  repository around it has its own lockfile). */
export default {
  output: "standalone",
  poweredByHeader: false,
  outputFileTracingRoot: import.meta.dirname,
  turbopack: { root: import.meta.dirname },
};
