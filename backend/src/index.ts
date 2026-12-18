import "dotenv/config";
import cors from "cors";
import express from "express";
import type { HealthResponse, JobsResponse, StatusResponse } from "../../shared/types.js";
import { FUJI_CHAIN_ID } from "../../shared/types.js";

const app = express();
const startedAt = Date.now();
const port = Number(process.env.PORT ?? 8787);
const contractAddress = process.env.ESCROW_ADDRESS || null;

app.use(cors({ origin: process.env.CORS_ORIGIN ?? "*" }));
app.use(express.json({ limit: "1mb" }));

app.get("/api/health", (_req, res) => {
  const body: HealthResponse = {
    ok: true,
    service: "avaxcrew",
    chainId: FUJI_CHAIN_ID,
    contractAddress,
    uptimeSeconds: Math.floor((Date.now() - startedAt) / 1000),
  };
  res.json(body);
});

// Skeleton responses. Replace with live chain reads (see TASKS.md).
app.get("/api/status", (_req, res) => {
  const body: StatusResponse = {
    chainId: FUJI_CHAIN_ID,
    network: "avalanche-fuji",
    rpcUrl: process.env.FUJI_RPC_URL ?? "https://api.avax-test.network/ext/bc/C/rpc",
    contractAddress,
    contractSnowtraceUrl: contractAddress ? `https://testnet.snowtrace.io/address/${contractAddress}` : null,
    passScore: Number(process.env.PASS_SCORE ?? 70),
    agents: [],
    systemWallets: [],
    llmProvider: "none",
  };
  res.json(body);
});

app.get("/api/jobs", (_req, res) => {
  const body: JobsResponse = { jobs: [] };
  res.json(body);
});

app.post("/api/jobs", (_req, res) => {
  res.status(501).json({ error: "not implemented" });
});

app.get("/api/jobs/:id/stream", (_req, res) => {
  res.status(501).json({ error: "not implemented" });
});

app.listen(port, () => {
  console.log(`AvaxCrew backend listening on http://localhost:${port}`);
});
