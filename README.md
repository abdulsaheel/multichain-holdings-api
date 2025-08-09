Multichain Holdings API

A multi-chain holdings aggregator with dynamic chain routing, per-chain handlers, blacklisting, image overrides, and an in-memory background cache.

Quickstart

- Build and run:
  ```
  cargo run
  ```
- Endpoints:
  - GET /health
  - GET /tokens — global (optional: ?address=...)
  - GET /{chain}/tokens — chain-specific (optional: ?address=...)

Config

config.toml defines chains dynamically. Example (EVM via Routescan, Solana, Starknet, Sui, BTC testnet4):

```
[network]
port = 3030

[ethereum_sepolia]
handler = "routescan"
base_url = ""
wallet_address = "0x..."
fallback_image_url = "https://.../logo.png"
fallback_tokens = []
return_native = true
blacklisted_tokens = []
chain_id = "11155111"
cache = true
cache_ttl_secs = 60
```

- handler: one of routescan, blockscout, solana, starkscan, sui, bitcoin.
- address query param overrides wallet_address per request.
- blacklisted_tokens: symbols or addresses to exclude.
- cache and cache_ttl_secs: enable/disable caching and per-chain TTL.

Caching

- Background warm-up fetch fills cache on startup.
- Background refresher updates each chain only when its cache entry is expired based on cache_ttl_secs.
- Request path never calls upstreams when cache = true.

Error responses

- Unknown chain:
  ```
  {"error":"Chain not found or not supported","chain":"<name>","available_chains":["..."]}
  ```

Build

```
cargo build
```

Logging

- Uses env_logger with log.
- Control verbosity via RUSTLOG, e.g. RUST_LOG=info or RUST_LOG=debug.

License

MIT
