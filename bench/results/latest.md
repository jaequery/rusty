Rusty 0.1.0 vs Next.js 16.4.6, measured 2026-12-21.

**Throughput and latency** (higher req/s and lower latency are better)

| Page | Rusty req/s | Next.js req/s | Rusty p50 / p99 ms | Next.js p50 / p99 ms | Throughput |
| --- | ---: | ---: | ---: | ---: | --- |
| Static page `/` | 22,640 | 1,052 | 1.97 / 6.53 | 43.0 / 91.4 | 22× Rusty |
| Dynamic page (1 SQLite row) `/items/42` | 2,967 | 295 | 15.1 / 45.6 | 165.8 / 244.2 | 10× Rusty |
| List of 100 rows `/list` | 1,635 | 165 | 27.6 / 68.3 | 299.3 / 1190.8 | 9.9× Rusty |
| Interactive widget `/counter` | 11,302 | 1,229 | 4.24 / 9.98 | 38.9 / 78.2 | 9.2× Rusty |
| JSON API (100 rows) `/api/items` | 2,414 | 581 | 19.9 / 43.1 | 82.4 / 177.1 | 4.2× Rusty |

**Server cost under load** (lower is better)

| Page | Rusty peak RSS MB | Next.js peak RSS MB | Rusty CPU µs/req | Next.js CPU µs/req | CPU per request |
| --- | ---: | ---: | ---: | ---: | --- |
| `/` | 10.3 | 405.0 | 65 | 1,026 | 16× Rusty |
| `/items/42` | 66.7 | 476.6 | 606 | 3,890 | 6.4× Rusty |
| `/list` | 75.0 | 501.7 | 1,022 | 7,219 | 7.1× Rusty |
| `/counter` | 101.8 | 508.1 | 219 | 867 | 4.0× Rusty |
| `/api/items` | 102.0 | 517.1 | 761 | 1,816 | 2.4× Rusty |

**Bytes shipped on first view** (HTML or JSON document, plus the scripts it loads; gzip level 6, KB; lower is better)

| Page | Rusty document | Next.js document | Rusty JS + WASM | Next.js JS | Total |
| --- | ---: | ---: | ---: | ---: | --- |
| `/` | 0.6 | 2.1 | 4.3 | 131.7 | 27× Rusty |
| `/items/42` | 0.5 | 2.1 | 4.3 | 131.7 | 28× Rusty |
| `/list` | 2.0 | 6.5 | 4.3 | 131.7 | 22× Rusty |
| `/counter` | 1.1 | 2.0 | 9.1 + 45.2 | 132.1 | 2.4× Rusty |
| `/api/items` | 1.4 | 1.4 | 0 | 0 | same |

**Startup and idle memory** (lower is better)

|  | Rusty | Next.js |  |
| --- | ---: | ---: | --- |
| Cold start to first 200 (ms, median) | 27.1 | 785.4 | 29× Rusty |
| Idle RSS after start (MB) | 10.3 | 188.8 | 18× Rusty |

Machine: GenuineIntel family 6 model 143, 4 cores, 16 GB, Debian GNU/Linux 12 (bookworm) (kernel 4.19.0-gvisor); v24.22.3, rustc 1.100.1 (20ddd0171 2026-11-25), oha 1.17.0. A cloud VM in a gVisor sandbox (Sapphire Rapids class): gVisor's user-space network stack and syscall overhead lower the absolute numbers for both apps; compare the ratios.

Method: 3 runs per page, each on a freshly started server; 3 s warmup then 10 s at 50 concurrent keep-alive connections; medians across runs. Server pinned to CPUs 0-1, load generator to 2-3. Cold start: median of 5 starts.
