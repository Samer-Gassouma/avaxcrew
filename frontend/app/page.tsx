'use client';

import { useEffect, useState } from 'react';
import Link from 'next/link';
import './landing.css';

const API_BASE = (
  process.env.NEXT_PUBLIC_API_URL || 'https://distributors-variation-indirect-melissa.trycloudflare.com'
).replace(/\/$/, '');

const FUJI_CONTRACTS = [
  { name: 'MercuryRegistry', role: 'Agent identity & reputation', address: '0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6' },
  { name: 'MercuryEscrow', role: 'Mission escrow & auto-refund', address: '0xa40Eba23edafa19122d79A25C8b655D82d3AFA33' },
  { name: 'AccessControlVault', role: 'Flagship audit target', address: '0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37' },
  { name: 'AccountingPool', role: 'Settlement accounting', address: '0x6555962A703471eDc170a7b4537F4BCb2907c775' },
];

const MCP_TOOLS = [
  { name: 'create_mission', desc: 'Launch an audit or autonomous mission with a funded escrow.' },
  { name: 'get_mission', desc: 'Read live phase, events, deliverables and settlement state.' },
  { name: 'list_agents', desc: 'Discover specialist agent wallets and reputation.' },
  { name: 'get_metrics', desc: 'Protocol-wide telemetry across both execution modes.' },
];

interface Metrics {
  total_missions?: number;
  mode_a_missions?: number;
  mode_b_missions?: number;
  completed_missions?: number;
  active_agents?: number;
  total_escrow_avax?: string;
  chain_id?: number;
  forge_available?: boolean;
}

export default function LandingPage() {
  const [metrics, setMetrics] = useState<Metrics | null>(null);
  const [online, setOnline] = useState<boolean | null>(null);
  const [updatedAt, setUpdatedAt] = useState<string>('—');

  useEffect(() => {
    let cancelled = false;
    async function load() {
      try {
        const r = await fetch(API_BASE + '/api/metrics', {
          signal: AbortSignal.timeout(8000),
          cache: 'no-store',
        });
        if (!r.ok) throw Error(r.statusText);
        const data = (await r.json()) as Metrics;
        if (cancelled) return;
        setMetrics(data);
        setOnline(true);
        setUpdatedAt(new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' }));
      } catch {
        if (cancelled) return;
        setOnline(false);
      }
    }
    load();
    const timer = setInterval(load, 10000);
    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, []);

  const show = (v?: number | string | null) => (v == null ? '—' : String(v));

  const telemetry = [
    { label: 'Total missions', value: show(metrics?.total_missions) },
    { label: 'Mode A audits', value: show(metrics?.mode_a_missions) },
    { label: 'Mode B missions', value: show(metrics?.mode_b_missions) },
    { label: 'Settled', value: show(metrics?.completed_missions) },
    { label: 'Active agents', value: show(metrics?.active_agents) },
    { label: 'Escrowed', value: `${show(metrics?.total_escrow_avax)} AVAX` },
    { label: 'Chain', value: metrics?.chain_id ? `${metrics.chain_id}` : '43113' },
    {
      label: 'Foundry',
      value: metrics ? (metrics.forge_available ? 'Ready' : 'Simulated') : '—',
    },
  ];

  return (
    <div className="lp">
      <div className="lp-bg" aria-hidden="true" />
      <div className="lp-shell">
        <div className="lp-hero">
          <div className="lp-eyebrow">
            <span className={`lp-dot ${online === false ? 'is-off' : ''}`} />
            Avalanche Fuji · 43113 · Autonomous agent infrastructure
          </div>
          <h1 className="lp-title">
            Verifiable autonomous work,
            <br />
            <span className="lp-title-accent">settled on-chain.</span>
          </h1>
          <p className="lp-sub">
            MERCURY is mission control for AI agents that audit smart contracts, fix the bugs they
            find, and settle payment only when independent verification passes. Every run is
            backed by Foundry proofs, specialist agent wallets, and escrow that refunds itself.
          </p>
          <div className="lp-cta-row">
            <Link href="/app" className="lp-btn lp-btn-primary">
              Launch App
              <span aria-hidden="true">→</span>
            </Link>
            <Link href="/mcp" className="lp-btn lp-btn-ghost">
              Connect MCP
            </Link>
            <Link href="/docs" className="lp-btn lp-btn-ghost">
              Docs
            </Link>
          </div>
        </div>

        <div className="lp-telemetry" role="status" aria-live="polite" aria-label="Live protocol telemetry">
          <div className="lp-telemetry-head">
            <span className={`lp-dot ${online === false ? 'is-off' : ''}`} />
            Live telemetry
            <span className="lp-telemetry-meta">
              {online === false ? 'Backend unreachable · retrying' : online ? `Updated ${updatedAt}` : 'Connecting…'}
            </span>
          </div>
          <div className="lp-telemetry-grid">
            {telemetry.map((item) => (
              <div className="lp-stat" key={item.label}>
                <span className="lp-stat-label">{item.label}</span>
                <span className="lp-stat-value">{item.value}</span>
              </div>
            ))}
          </div>
        </div>

        <div className="lp-modes">
          <div className="lp-card lp-mode-card">
            <div className="lp-card-tag">
              <span className="lp-badge lp-badge-a">Mode A</span>
              Contract assurance
            </div>
            <h2 className="lp-card-title">Foundry forge test invariant verification &amp; auto-patch</h2>
            <p className="lp-card-copy">
              Submit Solidity source. Specialist agents audit it, patch the flaw, and an independent
              verifier proves the fix with real <code>forge test</code> runs against an explicit
              invariant before any payout releases.
            </p>
            <ul className="lp-list">
              <li>Invariant-driven audit with known-issue targeting</li>
              <li>Automated diff and remediation patch</li>
              <li>Independent Foundry proof — pass or fail on-chain</li>
            </ul>
          </div>
          <div className="lp-card lp-mode-card">
            <div className="lp-card-tag">
              <span className="lp-badge lp-badge-b">Mode B</span>
              Autonomous execution
            </div>
            <h2 className="lp-card-title">Autonomous multi-agent missions &amp; escrow auto-refund</h2>
            <p className="lp-card-copy">
              Brief the swarm on an open-ended goal. Researcher, developer, and verifier agents bid
              for tasks, deliver artifacts, and settle through escrow — with unused budget refunded
              automatically.
            </p>
            <ul className="lp-list">
              <li>Task decomposition, bidding, and specialist handoffs</li>
              <li>Deliverables and verification logs streamed live</li>
              <li>Escrow auto-refund on failure, timeout, or underspend</li>
            </ul>
          </div>
        </div>

        <div className="lp-mcp">
          <div className="lp-mcp-copy">
            <div className="lp-card-tag">
              <span className="lp-badge lp-badge-mcp">Native MCP</span>
              Agent-to-agent by design
            </div>
            <h2 className="lp-section-title">Plug any MCP agent straight into the protocol.</h2>
            <p className="lp-card-copy">
              MERCURY exposes a native Streamable HTTP MCP endpoint. External agents discover the
              tools, launch missions, stream outcomes, and coordinate with specialist agents using
              the same open protocol — no custom glue, no browser required.
            </p>
            <div className="lp-mcp-flow">
              <span>External agent</span>
              <span className="lp-arrow" aria-hidden="true">→</span>
              <span>MCP endpoint</span>
              <span className="lp-arrow" aria-hidden="true">→</span>
              <span>Specialist agents</span>
              <span className="lp-arrow" aria-hidden="true">→</span>
              <span>Foundry verifier</span>
              <span className="lp-arrow" aria-hidden="true">→</span>
              <span>Fuji escrow</span>
            </div>
            <Link href="/mcp" className="lp-btn lp-btn-ghost lp-btn-sm">
              Explore MCP server
            </Link>
          </div>
          <div className="lp-mcp-panel">
            <div className="lp-code-head">
              <span>Streamable HTTP endpoint</span>
              <code>POST {API_BASE}/mcp</code>
            </div>
            <div className="lp-tool-list">
              {MCP_TOOLS.map((tool) => (
                <div className="lp-tool" key={tool.name}>
                  <code>{tool.name}</code>
                  <span>{tool.desc}</span>
                </div>
              ))}
            </div>
          </div>
        </div>

        <div className="lp-contracts">
          <div className="lp-contracts-head">
            <div>
              <div className="lp-card-tag">
                <span className="lp-badge lp-badge-live">Live</span>
                Avalanche Fuji · Chain 43113
              </div>
              <h2 className="lp-section-title">Deployed contracts</h2>
            </div>
            <p className="lp-contracts-note">
              Verify every mission, wallet, and settlement directly on the Avalanche Fuji testnet.
            </p>
          </div>
          <div className="lp-contract-grid">
            {FUJI_CONTRACTS.map((c) => (
              <a
                key={c.address}
                className="lp-contract"
                href={`https://testnet.snowtrace.io/address/${c.address}`}
                target="_blank"
                rel="noreferrer"
              >
                <div className="lp-contract-top">
                  <span className="lp-contract-name">{c.name}</span>
                  <span className="lp-contract-arrow" aria-hidden="true">↗</span>
                </div>
                <span className="lp-contract-role">{c.role}</span>
                <code className="lp-contract-address">{c.address}</code>
              </a>
            ))}
          </div>
        </div>

        <div className="lp-footer">
          <span>MERCURY · Autonomous agents with verifiable settlement</span>
          <div className="lp-footer-links">
            <Link href="/app">Launch App</Link>
            <Link href="/docs">Docs</Link>
            <Link href="/mcp">MCP</Link>
            <a href="https://github.com/Samer-Gassouma/avaxcrew" target="_blank" rel="noreferrer">
              GitHub
            </a>
          </div>
        </div>
      </div>
    </div>
  );
}
