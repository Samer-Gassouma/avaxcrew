# MERCURY backend

Rust + Axum + WebSockets + alloy, Avalanche Fuji (chain id 43113, RPC https://api.avax-test.network/ext/bc/C/rpc). Port 8000.

```bash
cp .env.example .env
cargo build
cargo run -- serve
curl http://localhost:8000/api/health
```
