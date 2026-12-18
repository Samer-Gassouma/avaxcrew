# MERCURY backend

Rust + Axum + WebSockets + alloy, Avalanche Fuji (chain id 43113, RPC https://api.avax-test.network/ext/bc/C/rpc). Port 8000.

```bash
cp .env.example .env
cargo build
cargo run -- serve
curl http://localhost:8000/api/health
```

## CLI

```bash
cargo run -- serve [--port <PORT>]   # HTTP + WebSocket API
cargo run -- status                  # aligned backend/chain status summary
cargo run -- run --mode audit --prompt "Audit and repair the vault" --budget 1
```

`status` and `run` print a crisp, human-readable summary by default; add
`--json` to either command for the raw payload (the exact JSON the HTTP API
returns), e.g. `cargo run -- status --json`.
