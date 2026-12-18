import { existsSync, readFileSync, writeFileSync, chmodSync } from "node:fs";
import { resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { generatePrivateKey, privateKeyToAccount } from "viem/accounts";

// Generates the four MERCURY Fuji wallets and stores the keys only in backend/.env (gitignored).
// Prints public addresses only. Existing keys in .env are kept.

const here = dirname(fileURLToPath(import.meta.url));
const envPath = resolve(here, "..", ".env");

const ROLES = [
  { name: "BUYER", key: "BUYER_PRIVATE_KEY" },
  { name: "RESEARCHER", key: "RESEARCHER_PRIVATE_KEY" },
  { name: "DEVELOPER", key: "DEVELOPER_PRIVATE_KEY" },
  { name: "VERIFIER", key: "VERIFIER_PRIVATE_KEY" },
] as const;

function parseEnv(text: string): Map<string, string> {
  const map = new Map<string, string>();
  for (const line of text.split(/\r?\n/)) {
    const m = line.match(/^\s*([A-Z0-9_]+)\s*=\s*(.*)$/);
    if (m) map.set(m[1], m[2].trim());
  }
  return map;
}

const existingText = existsSync(envPath) ? readFileSync(envPath, "utf8") : "";
const env = parseEnv(existingText);
const additions: string[] = [];

const defaults: Record<string, string> = {
  FUJI_RPC_URL: "https://api.avax-test.network/ext/bc/C/rpc",
  CHAIN_ID: "43113",
};
for (const [k, v] of Object.entries(defaults)) {
  if (!env.has(k)) additions.push(`${k}=${v}`);
}

const rows: { name: string; address: string; status: string }[] = [];
for (const role of ROLES) {
  let pk = env.get(role.key);
  let status = "existing";
  if (!pk || !/^0x[0-9a-fA-F]{64}$/.test(pk)) {
    pk = generatePrivateKey();
    additions.push(`${role.key}=${pk}`);
    status = "generated";
  }
  rows.push({ name: role.name, address: privateKeyToAccount(pk as `0x${string}`).address, status });
}

if (additions.length > 0) {
  const prefix = existingText.length > 0 && !existingText.endsWith("\n") ? "\n" : "";
  writeFileSync(envPath, existingText + prefix + additions.join("\n") + "\n", { mode: 0o600 });
}
chmodSync(envPath, 0o600);

console.log("MERCURY Fuji wallets (public addresses only). Keys are stored in backend/.env");
for (const r of rows) console.log(`${r.name.padEnd(11)} ${r.address}  (${r.status})`);
console.log("Fund them at https://faucet.avax.network or https://go.team1.network/faucet");
