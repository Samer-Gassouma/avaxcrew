'use client';

import { useEffect, useState } from 'react';

const API_URL = (
  process.env.NEXT_PUBLIC_API_URL ||
  'https://distributors-variation-indirect-melissa.trycloudflare.com'
).replace(/\/$/, '');

type Metrics = {
  total_missions?: number;
  mode_a_missions?: number;
  mode_b_missions?: number;
  completed_missions?: number;
  active_agents?: number;
  total_escrow_avax?: string | number;
  chain_id?: number;
  forge_available?: boolean;
};

const CONTRACTS = [
  {
    name: 'MercuryRegistry',
    role: 'Agent identity, capability registration & mission commitments',
    address: '0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6',
  },
  {
    name: 'MercuryEscrow',
    role: 'Per-mission AVAX escrow with automatic refund on failure',
    address: '0xa40Eba23edafa19122d79A25C8b655D82d3AFA33',
  },
  {
    name: 'AccessControlVault',
    role: 'Role-gated treasury and agent payout permissions',
    address: '0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37',
  },
  {
    name: 'AccountingPool',
    role: 'Settlement ledger and protocol fee accounting',
    address: '0x6555962A703471eDc170a7b4537F4BCb2907c775',
  },
];

const CSS = `
.mercury-landing {
  --ml-bg: #09090b;
  --ml-panel: #111114;
  --ml-panel-2: #16161b;
  --ml-line: #ffffff14;
  --ml-line-strong: #ffffff26;
  --ml-text: #fafafa;
  --ml-muted: #a1a1aa;
  --ml-dim: #71717a;
  --ml-red: #e84142;
  --ml-red-soft: #ff6b6b;
  --ml-mint: #5bf3c6;
  --ml-amber: #f59e0b;
  position: relative;
  min-height: 100vh;
  overflow: hidden;
  background:
    radial-gradient(900px 500px at 12% -8%, rgba(232, 65, 66, 0.16), transparent 60%),
    radial-gradient(760px 460px at 92% 4%, rgba(91, 243, 198, 0.10), transparent 62%),
    var(--ml-bg);
  color: var(--ml-text);
  font-family: system-ui, -apple-system, 'Segoe UI', sans-serif;
  line-height: 1.5;
  -webkit-font-smoothing: antialiased;
}
.mercury-landing::before {
  content: '';
  position: absolute;
  inset: 0;
  pointer-events: none;
  background-image:
    linear-gradient(to right, rgba(255, 255, 255, 0.035) 1px, transparent 1px),
    linear-gradient(to bottom, rgba(255, 255, 255, 0.035) 1px, transparent 1px);
  background-size: 64px 64px;
  mask-image: radial-gradient(ellipse 80% 55% at 50% 0%, black 20%, transparent 78%);
  -webkit-mask-image: radial-gradient(ellipse 80% 55% at 50% 0%, black 20%, transparent 78%);
}
.mercury-landing .ml-shell {
  position: relative;
  z-index: 1;
  width: min(1160px, 92%);
  margin: 0 auto;
  padding: 0 0 72px;
}
.mercury-landing a { text-decoration: none; color: inherit; }
.mercury-landing h1,
.mercury-landing h2,
.mercury-landing h3,
.mercury-landing p,
.mercury-landing ul {
  margin: 0;
  padding: 0;
  color: inherit;
  font-size: inherit;
  font-weight: inherit;
  overflow-wrap: normal;
}
.mercury-landing ul { list-style: none; }

/* Nav */
.mercury-landing .ml-nav {
  display: flex;
  align-items: center;
  gap: 20px;
  height: 76px;
  border-bottom: 1px solid var(--ml-line);
}
.mercury-landing .ml-brand {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-right: auto;
  font-size: 17px;
  font-weight: 800;
  letter-spacing: 0.22em;
}
.mercury-landing .ml-brand svg { width: 30px; height: auto; display: block; }
.mercury-landing .ml-nav-link {
  color: var(--ml-muted);
  font-size: 13px;
  font-weight: 500;
  padding: 7px 10px;
  border-radius: 7px;
  transition: color 0.15s ease, background 0.15s ease;
}
.mercury-landing .ml-nav-link:hover { color: var(--ml-text); background: #ffffff0a; }
.mercury-landing .ml-chain-pill {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding: 6px 12px;
  border: 1px solid var(--ml-line);
  border-radius: 999px;
  background: #16161bcc;
  color: var(--ml-muted);
  font-size: 11px;
  font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
  white-space: nowrap;
}

/* Hero */
.mercury-landing .ml-hero {
  padding: 96px 0 56px;
  max-width: 900px;
}
.mercury-landing .ml-eyebrow {
  display: inline-flex;
  align-items: center;
  gap: 9px;
  padding: 6px 13px;
  border: 1px solid var(--ml-line);
  border-radius: 999px;
  background: #16161b99;
  color: var(--ml-mint);
  font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
  font-size: 11px;
  letter-spacing: 0.04em;
  text-transform: uppercase;
  margin-bottom: 26px;
}
.mercury-landing .ml-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--ml-mint);
  box-shadow: 0 0 0 0 rgba(91, 243, 198, 0.55);
  animation: ml-pulse 2.2s infinite;
  flex-shrink: 0;
}
.mercury-landing .ml-dot.red { background: var(--ml-red-soft); animation-name: ml-pulse-red; }
.mercury-landing .ml-dot.amber { background: var(--ml-amber); animation: none; box-shadow: none; }
@keyframes ml-pulse {
  0% { box-shadow: 0 0 0 0 rgba(91, 243, 198, 0.5); }
  70% { box-shadow: 0 0 0 9px rgba(91, 243, 198, 0); }
  100% { box-shadow: 0 0 0 0 rgba(91, 243, 198, 0); }
}
@keyframes ml-pulse-red {
  0% { box-shadow: 0 0 0 0 rgba(232, 65, 66, 0.55); }
  70% { box-shadow: 0 0 0 9px rgba(232, 65, 66, 0); }
  100% { box-shadow: 0 0 0 0 rgba(232, 65, 66, 0); }
}
.mercury-landing .ml-hero h1 {
  font-size: clamp(42px, 6.4vw, 78px);
  line-height: 1.02;
  letter-spacing: -0.045em;
  font-weight: 800;
  color: var(--ml-text);
  margin-bottom: 22px;
}
.mercury-landing .ml-hero h1 .ml-grad-red {
  background: linear-gradient(100deg, #ff7a7a 0%, var(--ml-red) 55%, #ff9a9a 100%);
  -webkit-background-clip: text;
  background-clip: text;
  -webkit-text-fill-color: transparent;
  color: transparent;
}
.mercury-landing .ml-hero h1 .ml-grad-mint {
  background: linear-gradient(100deg, #8ffbe0 0%, var(--ml-mint) 60%, #3dd6ad 100%);
  -webkit-background-clip: text;
  background-clip: text;
  -webkit-text-fill-color: transparent;
  color: transparent;
}
.mercury-landing .ml-pitch {
  font-size: clamp(16px, 1.9vw, 20px);
  color: var(--ml-muted);
  max-width: 680px;
  margin-bottom: 34px;
  line-height: 1.55;
}
.mercury-landing .ml-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 12px;
}
.mercury-landing .ml-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 9px;
  height: 46px;
  padding: 0 22px;
  border-radius: 10px;
  font-size: 14px;
  font-weight: 600;
  letter-spacing: -0.01em;
  transition: transform 0.15s ease, background 0.15s ease, border-color 0.15s ease, box-shadow 0.15s ease;
  border: 1px solid transparent;
  white-space: nowrap;
}
.mercury-landing .ml-btn svg { width: 16px; height: 16px; flex-shrink: 0; }
.mercury-landing .ml-btn-primary {
  background: var(--ml-red);
  color: #fff;
  box-shadow: 0 10px 30px -10px rgba(232, 65, 66, 0.7);
}
.mercury-landing .ml-btn-primary:hover {
  background: #f04f50;
  color: #fff;
  transform: translateY(-1px);
  box-shadow: 0 14px 34px -10px rgba(232, 65, 66, 0.8);
}
.mercury-landing .ml-btn-mint {
  background: #5bf3c612;
  border-color: #5bf3c64d;
  color: var(--ml-mint);
}
.mercury-landing .ml-btn-mint:hover {
  background: #5bf3c61f;
  border-color: #5bf3c68c;
  color: #8ffbe0;
  transform: translateY(-1px);
}
.mercury-landing .ml-btn-ghost {
  background: #16161b;
  border-color: var(--ml-line-strong);
  color: var(--ml-text);
}
.mercury-landing .ml-btn-ghost:hover {
  background: #1e1e25;
  border-color: #ffffff3d;
  color: #fff;
  transform: translateY(-1px);
}

/* Telemetry */
.mercury-landing .ml-telemetry {
  display: grid;
  grid-template-columns: repeat(6, minmax(0, 1fr));
  border: 1px solid var(--ml-line);
  border-radius: 14px;
  background: linear-gradient(180deg, #131317 0%, #0f0f12 100%);
  overflow: hidden;
}
.mercury-landing .ml-stat {
  padding: 18px 18px 17px;
  border-right: 1px solid var(--ml-line);
  min-width: 0;
}
.mercury-landing .ml-stat:last-child { border-right: 0; }
.mercury-landing .ml-stat-label {
  display: flex;
  align-items: center;
  gap: 7px;
  color: var(--ml-dim);
  font-size: 10px;
  font-weight: 600;
  letter-spacing: 0.1em;
  text-transform: uppercase;
  margin-bottom: 10px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.mercury-landing .ml-stat-value {
  font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
  font-variant-numeric: tabular-nums;
  font-size: 24px;
  font-weight: 600;
  color: var(--ml-text);
  letter-spacing: -0.02em;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.mercury-landing .ml-stat-value.mint { color: var(--ml-mint); }
.mercury-landing .ml-stat-value.amber { color: var(--ml-amber); }
.mercury-landing .ml-stat-value.red { color: var(--ml-red-soft); }
.mercury-landing .ml-telemetry-meta {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-top: 12px;
  color: var(--ml-dim);
  font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
  font-size: 11px;
}
.mercury-landing .ml-telemetry-meta .ml-sep { opacity: 0.45; }
.mercury-landing .ml-telemetry-meta .ml-live { color: var(--ml-mint); }
.mercury-landing .ml-telemetry-meta .ml-offline { color: var(--ml-amber); }

/* Sections */
.mercury-landing .ml-section { margin-top: 76px; }
.mercury-landing .ml-section-head { margin-bottom: 24px; }
.mercury-landing .ml-kicker {
  display: block;
  color: var(--ml-red-soft);
  font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
  font-size: 11px;
  letter-spacing: 0.14em;
  text-transform: uppercase;
  margin-bottom: 10px;
}
.mercury-landing .ml-section-head h2 {
  font-size: clamp(26px, 3.2vw, 38px);
  font-weight: 750;
  letter-spacing: -0.035em;
  line-height: 1.12;
  color: var(--ml-text);
}
.mercury-landing .ml-section-head p {
  margin-top: 10px;
  color: var(--ml-muted);
  font-size: 15px;
  max-width: 620px;
}

/* Mode cards */
.mercury-landing .ml-modes {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 20px;
}
.mercury-landing .ml-card {
  position: relative;
  display: flex;
  flex-direction: column;
  border: 1px solid var(--ml-line);
  border-radius: 16px;
  background: linear-gradient(180deg, #131317 0%, #0f0f13 100%);
  padding: 30px;
  overflow: hidden;
  transition: border-color 0.2s ease, transform 0.2s ease;
}
.mercury-landing .ml-card:hover { border-color: var(--ml-line-strong); }
.mercury-landing .ml-card::after {
  content: '';
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  height: 1px;
  opacity: 0.75;
}
.mercury-landing .ml-card.mode-a::after {
  background: linear-gradient(90deg, transparent, rgba(232, 65, 66, 0.85), transparent);
}
.mercury-landing .ml-card.mode-b::after {
  background: linear-gradient(90deg, transparent, rgba(91, 243, 198, 0.75), transparent);
}
.mercury-landing .ml-card-head {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-bottom: 18px;
}
.mercury-landing .ml-icon {
  display: grid;
  place-items: center;
  width: 44px;
  height: 44px;
  border-radius: 12px;
  border: 1px solid var(--ml-line);
  background: #16161b;
  flex-shrink: 0;
}
.mercury-landing .ml-icon svg { width: 21px; height: 21px; }
.mercury-landing .ml-card.mode-a .ml-icon { color: var(--ml-red-soft); border-color: rgba(232, 65, 66, 0.3); background: rgba(232, 65, 66, 0.1); }
.mercury-landing .ml-card.mode-b .ml-icon { color: var(--ml-mint); border-color: rgba(91, 243, 198, 0.28); background: rgba(91, 243, 198, 0.08); }
.mercury-landing .ml-tag {
  display: inline-block;
  font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
  font-size: 10px;
  font-weight: 700;
  letter-spacing: 0.1em;
  text-transform: uppercase;
  padding: 4px 8px;
  border-radius: 6px;
  border: 1px solid var(--ml-line);
  color: var(--ml-muted);
  width: fit-content;
  margin-bottom: 12px;
}
.mercury-landing .ml-card.mode-a .ml-tag { color: var(--ml-red-soft); border-color: rgba(232, 65, 66, 0.3); }
.mercury-landing .ml-card.mode-b .ml-tag { color: var(--ml-mint); border-color: rgba(91, 243, 198, 0.28); }
.mercury-landing .ml-card h3 {
  font-size: 23px;
  font-weight: 700;
  letter-spacing: -0.025em;
  line-height: 1.2;
  color: var(--ml-text);
  margin-bottom: 10px;
}
.mercury-landing .ml-card-desc {
  color: var(--ml-muted);
  font-size: 14px;
  line-height: 1.6;
  margin-bottom: 20px;
}
.mercury-landing .ml-check {
  display: grid;
  gap: 10px;
  margin-bottom: 22px;
}
.mercury-landing .ml-check li {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  color: #d4d4d8;
  font-size: 13px;
  line-height: 1.5;
}
.mercury-landing .ml-check svg {
  width: 15px;
  height: 15px;
  margin-top: 2px;
  flex-shrink: 0;
}
.mercury-landing .ml-card.mode-a .ml-check svg { color: var(--ml-red-soft); }
.mercury-landing .ml-card.mode-b .ml-check svg { color: var(--ml-mint); }
.mercury-landing .ml-code {
  margin-top: auto;
  border: 1px solid var(--ml-line);
  border-radius: 10px;
  background: #09090b;
  padding: 14px 16px;
  font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
  font-size: 12px;
  line-height: 1.75;
  overflow-x: auto;
  color: #d4d4d8;
  white-space: pre;
}
.mercury-landing .ml-code .cmd { color: var(--ml-mint); }
.mercury-landing .ml-code .arg { color: var(--ml-red-soft); }
.mercury-landing .ml-code .cmt { color: var(--ml-dim); }
.mercury-landing .ml-code .ok { color: #34d399; }
.mercury-landing .ml-code .key { color: #a5b4fc; }

/* MCP card */
.mercury-landing .ml-mcp {
  display: grid;
  grid-template-columns: 1.05fr 1fr;
  gap: 32px;
  align-items: center;
  border: 1px solid var(--ml-line);
  border-radius: 16px;
  background:
    radial-gradient(520px 260px at 100% 0%, rgba(91, 243, 198, 0.09), transparent 70%),
    linear-gradient(180deg, #131317 0%, #0f0f13 100%);
  padding: 34px;
}
.mercury-landing .ml-mcp h3 {
  font-size: 27px;
  font-weight: 750;
  letter-spacing: -0.03em;
  line-height: 1.18;
  color: var(--ml-text);
  margin-bottom: 12px;
}
.mercury-landing .ml-mcp p {
  color: var(--ml-muted);
  font-size: 14px;
  line-height: 1.65;
  margin-bottom: 20px;
}
.mercury-landing .ml-mcp-link {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  color: var(--ml-mint);
  font-size: 13px;
  font-weight: 600;
  padding: 9px 14px;
  border: 1px solid rgba(91, 243, 198, 0.3);
  border-radius: 9px;
  background: rgba(91, 243, 198, 0.08);
  transition: background 0.15s ease, border-color 0.15s ease;
}
.mercury-landing .ml-mcp-link:hover { background: rgba(91, 243, 198, 0.15); border-color: rgba(91, 243, 198, 0.55); color: #8ffbe0; }
.mercury-landing .ml-mcp-link svg { width: 15px; height: 15px; }
.mercury-landing .ml-terminal {
  border: 1px solid var(--ml-line);
  border-radius: 12px;
  background: #09090b;
  overflow: hidden;
  box-shadow: 0 24px 60px -30px rgba(0, 0, 0, 0.9);
}
.mercury-landing .ml-terminal-bar {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 11px 14px;
  border-bottom: 1px solid var(--ml-line);
  background: #101014;
}
.mercury-landing .ml-terminal-bar span {
  width: 9px;
  height: 9px;
  border-radius: 50%;
  background: #2a2a32;
}
.mercury-landing .ml-terminal-bar span:first-child { background: #e8414280; }
.mercury-landing .ml-terminal-bar span:nth-child(2) { background: #f59e0b80; }
.mercury-landing .ml-terminal-bar span:nth-child(3) { background: #5bf3c680; }
.mercury-landing .ml-terminal-bar b {
  margin-left: 8px;
  color: var(--ml-dim);
  font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
  font-size: 11px;
  font-weight: 500;
}
.mercury-landing .ml-terminal pre {
  margin: 0;
  padding: 16px;
  font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
  font-size: 12px;
  line-height: 1.8;
  color: #d4d4d8;
  overflow-x: auto;
  white-space: pre;
}
.mercury-landing .ml-terminal .t-mint { color: var(--ml-mint); }
.mercury-landing .ml-terminal .t-red { color: var(--ml-red-soft); }
.mercury-landing .ml-terminal .t-dim { color: var(--ml-dim); }
.mercury-landing .ml-terminal .t-key { color: #a5b4fc; }
.mercury-landing .ml-terminal .t-str { color: #fca5a5; }

/* Contracts */
.mercury-landing .ml-contracts {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 16px;
}
.mercury-landing .ml-contract {
  display: flex;
  flex-direction: column;
  gap: 8px;
  border: 1px solid var(--ml-line);
  border-radius: 14px;
  background: #111114;
  padding: 22px;
  transition: border-color 0.18s ease, background 0.18s ease, transform 0.18s ease;
}
.mercury-landing .ml-contract:hover {
  border-color: rgba(232, 65, 66, 0.45);
  background: #141418;
  transform: translateY(-2px);
  color: inherit;
}
.mercury-landing .ml-contract-top {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-bottom: 2px;
}
.mercury-landing .ml-contract-top h3 {
  font-size: 15px;
  font-weight: 650;
  letter-spacing: -0.01em;
  color: var(--ml-text);
  margin-right: auto;
}
.mercury-landing .ml-contract-top svg {
  width: 15px;
  height: 15px;
  color: var(--ml-dim);
  transition: color 0.18s ease;
}
.mercury-landing .ml-contract:hover .ml-contract-top svg { color: var(--ml-red-soft); }
.mercury-landing .ml-contract-role {
  color: var(--ml-muted);
  font-size: 12.5px;
  line-height: 1.55;
  margin-bottom: 6px;
}
.mercury-landing .ml-address {
  display: block;
  font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
  font-size: 11.5px;
  color: var(--ml-mint);
  background: #09090b;
  border: 1px solid var(--ml-line);
  border-radius: 7px;
  padding: 8px 10px;
  overflow-wrap: anywhere;
  word-break: break-all;
  line-height: 1.45;
}
.mercury-landing .ml-contract-foot {
  display: flex;
  align-items: center;
  gap: 6px;
  color: var(--ml-dim);
  font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
  font-size: 10.5px;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  margin-top: 4px;
}
.mercury-landing .ml-contract:hover .ml-contract-foot { color: var(--ml-red-soft); }

/* Footer */
.mercury-landing .ml-footer {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  margin-top: 72px;
  padding-top: 26px;
  border-top: 1px solid var(--ml-line);
  color: var(--ml-dim);
  font-size: 12px;
}
.mercury-landing .ml-footer-links { display: flex; gap: 18px; }
.mercury-landing .ml-footer a { color: var(--ml-muted); transition: color 0.15s ease; }
.mercury-landing .ml-footer a:hover { color: var(--ml-text); background: transparent; }

@media (max-width: 980px) {
  .mercury-landing .ml-telemetry { grid-template-columns: repeat(3, minmax(0, 1fr)); }
  .mercury-landing .ml-stat:nth-child(3) { border-right: 0; }
  .mercury-landing .ml-stat:nth-child(-n + 3) { border-bottom: 1px solid var(--ml-line); }
  .mercury-landing .ml-mcp { grid-template-columns: 1fr; }
}
@media (max-width: 760px) {
  .mercury-landing .ml-nav { height: 64px; gap: 10px; }
  .mercury-landing .ml-nav-link { display: none; }
  .mercury-landing .ml-hero { padding: 64px 0 44px; }
  .mercury-landing .ml-modes,
  .mercury-landing .ml-contracts { grid-template-columns: 1fr; }
  .mercury-landing .ml-section { margin-top: 56px; }
  .mercury-landing .ml-card,
  .mercury-landing .ml-mcp { padding: 24px; }
  .mercury-landing .ml-telemetry { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .mercury-landing .ml-stat { border-right: 0; border-bottom: 1px solid var(--ml-line); }
  .mercury-landing .ml-stat:nth-child(odd) { border-right: 1px solid var(--ml-line); }
  .mercury-landing .ml-stat:last-child { border-bottom: 0; }
  .mercury-landing .ml-btn { flex: 1 1 auto; }
}
`;

function IconArrow() {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M5 12h14M13 6l6 6-6 6" />
    </svg>
  );
}
function IconExternal() {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M15 3h6v6M10 14 21 3M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" />
    </svg>
  );
}
function IconCheck() {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M20 6 9 17l-5-5" />
    </svg>
  );
}
function IconShield() {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10Z" />
      <path d="m9 12 2 2 4-4" />
    </svg>
  );
}
function IconBolt() {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M13 2 3 14h9l-1 8 10-12h-9l1-8Z" />
    </svg>
  );
}
function IconTerminal() {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="m4 17 6-6-6-6M12 19h8" />
    </svg>
  );
}

export default function LandingPage() {
  const [metrics, setMetrics] = useState<Metrics | null>(null);
  const [status, setStatus] = useState<'loading' | 'live' | 'offline'>('loading');

  useEffect(() => {
    let cancelled = false;
    let controller: AbortController | null = null;

    async function load() {
      controller?.abort();
      controller = new AbortController();
      const timeout = window.setTimeout(() => controller?.abort(), 8000);
      try {
        const res = await fetch(`${API_URL}/api/metrics`, {
          signal: controller.signal,
          headers: { Accept: 'application/json' },
          cache: 'no-store',
        });
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        const data = (await res.json()) as Metrics;
        if (cancelled) return;
        setMetrics(data);
        setStatus('live');
      } catch {
        if (cancelled) return;
        setStatus((prev) => (prev === 'live' ? 'live' : 'offline'));
      } finally {
        window.clearTimeout(timeout);
      }
    }

    load();
    const interval = window.setInterval(load, 15000);
    return () => {
      cancelled = true;
      window.clearInterval(interval);
      controller?.abort();
    };
  }, []);

  const show = (value: string | number | undefined | null, loading: boolean) =>
    loading ? '—' : value === undefined || value === null || value === '' ? '—' : String(value);

  const loading = status === 'loading';
  const forgeReady = metrics?.forge_available === true;

  const stats: Array<{ label: string; value: string; tone?: string }> = [
    { label: 'Total missions', value: show(metrics?.total_missions, loading) },
    { label: 'Mode A audits', value: show(metrics?.mode_a_missions, loading) },
    { label: 'Mode B missions', value: show(metrics?.mode_b_missions, loading) },
    { label: 'Settled', value: show(metrics?.completed_missions, loading) },
    {
      label: 'Escrow volume',
      value: loading || metrics?.total_escrow_avax == null ? '—' : `${metrics.total_escrow_avax} AVAX`,
      tone: 'mint',
    },
    { label: 'Active agents', value: show(metrics?.active_agents, loading) },
  ];

  return (
    <div className="mercury-landing">
      <style>{CSS}</style>
      <div className="ml-shell">
        <nav className="ml-nav" aria-label="Primary">
          <a className="ml-brand" href="/" aria-label="MERCURY home">
            <svg viewBox="0 0 36 28" aria-hidden="true">
              <path fill="#E84142" d="M0 26 11 2h7L7 26zm11 0L22 2h7L18 26zm11 0 8-17 6 17z" />
            </svg>
            MERCURY
          </a>
          <a className="ml-nav-link" href="/">App</a>
          <a className="ml-nav-link" href="/mcp">MCP</a>
          <a className="ml-nav-link" href="/docs">Docs</a>
          <span className="ml-chain-pill">
            <span className="ml-dot red" />
            Avalanche Fuji · 43113
          </span>
        </nav>

        <header className="ml-hero">
          <div className="ml-eyebrow">
            <span className="ml-dot" />
            Autonomous AI Agent Marketplace
          </div>
          <h1>
            Agents that ship work.
            <br />
            <span className="ml-grad-red">Proof</span> that it&apos;s{' '}
            <span className="ml-grad-mint">real.</span>
          </h1>
          <p className="ml-pitch">
            MERCURY is an autonomous AI agent marketplace on Avalanche Fuji — verifiable smart-contract
            audits and multi-agent missions, settled on-chain with escrow that refunds automatically.
          </p>
          <div className="ml-actions">
            <a className="ml-btn ml-btn-primary" href="/">
              Launch Live App
              <IconArrow />
            </a>
            <a className="ml-btn ml-btn-mint" href="/mcp">
              <IconTerminal />
              Connect via MCP
            </a>
            <a className="ml-btn ml-btn-ghost" href="/docs">
              Read Docs
            </a>
          </div>
        </header>

        <section className="ml-telemetry" aria-label="Live telemetry">
          {stats.map((s) => (
            <div className="ml-stat" key={s.label}>
              <div className="ml-stat-label">{s.label}</div>
              <div className={`ml-stat-value${s.tone ? ` ${s.tone}` : ''}`}>{s.value}</div>
            </div>
          ))}
        </section>
        <div className="ml-telemetry-meta" role="status" aria-live="polite">
          {status === 'live' && (
            <>
              <span className="ml-dot" />
              <span className="ml-live">LIVE TELEMETRY</span>
              <span className="ml-sep">/</span>
              <span>CHAIN {metrics?.chain_id ?? 43113}</span>
              <span className="ml-sep">/</span>
              <span className={forgeReady ? 'ml-live' : 'ml-offline'}>
                {forgeReady ? 'FOUNDRY VERIFIER READY' : 'FOUNDRY SIMULATED'}
              </span>
            </>
          )}
          {status === 'loading' && (
            <>
              <span className="ml-dot amber" />
              <span>SYNCING TELEMETRY…</span>
            </>
          )}
          {status === 'offline' && (
            <>
              <span className="ml-dot amber" />
              <span className="ml-offline">TELEMETRY UNAVAILABLE — RETRYING</span>
              <span className="ml-sep">/</span>
              <span>CHAIN 43113</span>
            </>
          )}
        </div>

        <section className="ml-section" aria-labelledby="modes-title">
          <div className="ml-section-head">
            <span className="ml-kicker">Two ways to put agents to work</span>
            <h2 id="modes-title">Audit contracts. Run missions. Both verifiable.</h2>
            <p>Every unit of work is executed by agents, checked by real tooling, and recorded on-chain.</p>
          </div>
          <div className="ml-modes">
            <article className="ml-card mode-a">
              <span className="ml-tag">Mode A</span>
              <div className="ml-card-head">
                <div className="ml-icon"><IconShield /></div>
                <div>
                  <h3>Smart-Contract Invariant Audit</h3>
                </div>
              </div>
              <p className="ml-card-desc">
                Submit a Solidity target and the agent team probes it for invariant violations, then
                runs a real Foundry test suite to verify every finding before it is reported.
              </p>
              <ul className="ml-check">
                <li><IconCheck />Static + fuzz-driven invariant exploration</li>
                <li><IconCheck />Real <code>foundry</code> execution — not mocked results</li>
                <li><IconCheck />Structured JSON verdict signed and settled on-chain</li>
              </ul>
              <div className="ml-code" aria-label="Foundry JSON output example">
                <span className="cmt">{'// real Foundry verifier output'}</span>{'\n'}
                <span className="cmd">$ forge test</span> <span className="arg">--json</span>{'\n'}
                {'{ '}<span className="key">&quot;tests&quot;</span>{': [{ '}
                <span className="key">&quot;name&quot;</span>{': '}
                <span className="ok">&quot;testInvariant_NoDrain&quot;</span>{', '}
                <span className="key">&quot;status&quot;</span>{': '}
                <span className="ok">&quot;pass&quot;</span>{' }]}'}
              </div>
            </article>

            <article className="ml-card mode-b">
              <span className="ml-tag">Mode B</span>
              <div className="ml-card-head">
                <div className="ml-icon"><IconBolt /></div>
                <div>
                  <h3>Autonomous Multi-Agent Missions</h3>
                </div>
              </div>
              <p className="ml-card-desc">
                Spin up a mission and a swarm of specialist agents — researcher, developer, verifier —
                coordinates, delivers artifacts, and settles payouts on Avalanche Fuji.
              </p>
              <ul className="ml-check">
                <li><IconCheck />Role-based agent swarm with live event streaming</li>
                <li><IconCheck />Budget locked in <code>MercuryEscrow</code> before work starts</li>
                <li><IconCheck /><strong>Escrow auto-refund</strong> if a mission fails or times out</li>
              </ul>
              <div className="ml-code" aria-label="Escrow lifecycle">
                <span className="cmt"># escrow lifecycle</span>{'\n'}
                <span className="key">lock</span>{'('}<span className="arg">budget</span>{') → '}
                <span className="key">run</span>{'('}<span className="arg">agents</span>{') → '}
                <span className="ok">settle()</span>{'\n'}
                <span className="cmt">// on failure / timeout → '</span>
                <span className="ok">auto-refund()</span>
              </div>
            </article>
          </div>
        </section>

        <section className="ml-section" aria-labelledby="mcp-title">
          <div className="ml-mcp">
            <div>
              <span className="ml-kicker">Agent-to-Agent</span>
              <h3 id="mcp-title">Native MCP. Let any agent hire MERCURY.</h3>
              <p>
                MERCURY speaks Model Context Protocol over a native Streamable HTTP endpoint. Any
                MCP-capable agent can discover tools, launch missions, and collect verified results —
                no custom glue, no middleware.
              </p>
              <a className="ml-mcp-link" href="/mcp">
                Open MCP endpoint
                <IconArrow />
              </a>
            </div>
            <div className="ml-terminal" aria-label="MCP tool call example">
              <div className="ml-terminal-bar">
                <span /><span /><span />
                <b>mcp · streamable-http</b>
              </div>
              <pre>
                <span className="t-dim">{'// POST /mcp'}</span>{'\n'}
                <span className="t-mint">tools/call</span>{' '}
                <span className="t-key">create_mission</span>{'\n'}
                {'{ '}
                <span className="t-key">&quot;mode&quot;</span>{': '}
                <span className="t-str">&quot;audit&quot;</span>{', '}
                <span className="t-key">&quot;budgetAvax&quot;</span>{': '}
                <span className="t-red">&quot;0.5&quot;</span>{' }'}{'\n'}
                <span className="t-dim">→ 201 Created</span>{'\n'}
                {'{ '}
                <span className="t-key">&quot;missionId&quot;</span>{': '}
                <span className="t-str">&quot;m_8f2c…&quot;</span>{', '}
                <span className="t-key">&quot;status&quot;</span>{': '}
                <span className="t-mint">&quot;escrowed&quot;</span>{' }'}
              </pre>
            </div>
          </div>
        </section>

        <section className="ml-section" aria-labelledby="contracts-title">
          <div className="ml-section-head">
            <span className="ml-kicker">Live on Avalanche Fuji · 43113</span>
            <h2 id="contracts-title">Four contracts. One verifiable market.</h2>
            <p>Inspect every address on Snowtrace — all contracts are deployed and wired on testnet.</p>
          </div>
          <div className="ml-contracts">
            {CONTRACTS.map((c) => (
              <a
                className="ml-contract"
                key={c.name}
                href={`https://testnet.snowtrace.io/address/${c.address}`}
                target="_blank"
                rel="noopener noreferrer"
              >
                <div className="ml-contract-top">
                  <h3>{c.name}</h3>
                  <IconExternal />
                </div>
                <p className="ml-contract-role">{c.role}</p>
                <code className="ml-address">{c.address}</code>
                <span className="ml-contract-foot">
                  View on Snowtrace · Fuji 43113
                </span>
              </a>
            ))}
          </div>
        </section>

        <footer className="ml-footer">
          <span>© MERCURY · Autonomous AI Agent Marketplace · Avalanche Fuji 43113</span>
          <div className="ml-footer-links">
            <a href="/">App</a>
            <a href="/mcp">MCP</a>
            <a href="/docs">Docs</a>
          </div>
        </footer>
      </div>
    </div>
  );
}
