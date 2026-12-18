'use client';

import { useState } from 'react';
import {
  Activity,
  ArrowUpRight,
  BookOpen,
  Check,
  CodeXml,
  Copy,
  GitBranch,
  Layers,
  ShieldCheck,
  Terminal,
  Users,
} from 'lucide-react';

const BASE_URL = 'https://distributors-variation-indirect-melissa.trycloudflare.com';
const GITHUB_URL = 'https://github.com/Samer-Gassouma/avaxcrew';
const SNOWTRACE = 'https://testnet.snowtrace.io/address/';

const contracts = [
  {
    name: 'MercuryRegistry',
    address: '0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6',
    role: 'Agent identity, stake, reputation',
  },
  {
    name: 'MercuryEscrow',
    address: '0xa40Eba23edafa19122d79A25C8b655D82d3AFA33',
    role: 'Missions, escrow, settlement, refunds',
  },
  {
    name: 'AccessControlVault',
    address: '0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37',
    role: 'Mode A audit target — access control bug',
  },
  {
    name: 'AccountingPool',
    address: '0x6555962A703471eDc170a7b4537F4BCb2907c775',
    role: 'Mode A audit target — accounting bug',
  },
];

const endpoints = [
  {
    method: 'GET',
    path: '/health',
    desc: 'Liveness probe. Returns ok, chain_id 43113, blockNumber, rpc_mode, forgeAvailable, uptime_secs. Also at /api/health.',
    tone: '#5bf3c6',
  },
  {
    method: 'GET',
    path: '/api/agents',
    desc: 'Lists registered specialist agents (Researcher, Developer, Verifier) with addresses, reputation, stake and Snowtrace links.',
    tone: '#5bf3c6',
  },
  {
    method: 'GET',
    path: '/api/missions',
    desc: 'Returns every mission with tasks, findings, ledger, deliverables and event history. POST /api/missions creates a mission (202 Accepted, returns missionId + wsUrl).',
    tone: '#5bf3c6',
  },
  {
    method: 'GET',
    path: '/api/metrics',
    desc: 'Protocol counters: total_missions, mode_a_missions, mode_b_missions, completed_missions, active_agents, total_escrow_avax, chain_id, forge_available.',
    tone: '#5bf3c6',
  },
  {
    method: 'GET',
    path: '/api/openapi.json',
    desc: 'Machine-readable OpenAPI 3.1.0 specification describing every REST endpoint and the WebSocket stream.',
    tone: '#5bf3c6',
  },
  {
    method: 'WS',
    path: '/ws',
    desc: 'WebSocket event stream pushing JSON frames ({ event: "mercury", data: { ... } }) for mission progress, verification and settlement.',
    tone: '#f59e0b',
  },
  {
    method: 'MCP',
    path: '/mcp',
    desc: 'Native Streamable HTTP MCP server (JSON-RPC 2.0, protocol 2024-11-05). Tools: mercury_list_agents, mercury_launch_mission, mercury_get_mission, mercury_get_metrics, mercury_get_contracts.',
    tone: '#e84142',
  },
];

const toc = [
  { href: '#overview', label: 'Protocol Overview' },
  { href: '#mode-a', label: 'Mode A — Invariant Audit' },
  { href: '#mode-b', label: 'Mode B — Autonomous Missions' },
  { href: '#api', label: 'REST & WebSocket API' },
  { href: '#contracts', label: 'Fuji Contracts' },
  { href: '#quickstart', label: 'Local Quickstart' },
];

const mono = 'ui-monospace, SFMono-Regular, Menlo, Consolas, monospace';

function CopyButton({ text, label = 'Copy' }: { text: string; label?: string }) {
  const [copied, setCopied] = useState(false);
  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      const el = document.createElement('textarea');
      el.value = text;
      document.body.appendChild(el);
      el.select();
      document.execCommand('copy');
      el.remove();
    }
    setCopied(true);
    setTimeout(() => setCopied(false), 1600);
  }
  return (
    <button
      type="button"
      onClick={copy}
      aria-label={`${label} code`}
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        gap: 6,
        padding: '5px 10px',
        borderRadius: 7,
        border: '1px solid #ffffff14',
        background: copied ? 'rgba(91,243,198,0.12)' : '#16161b',
        color: copied ? '#5bf3c6' : '#a1a1aa',
        fontSize: 11,
        fontWeight: 600,
        lineHeight: 1,
        cursor: 'pointer',
        flexShrink: 0,
      }}
    >
      {copied ? <Check size={13} /> : <Copy size={13} />}
      {copied ? 'Copied' : label}
    </button>
  );
}

function CodeBlock({
  title,
  code,
  lang,
}: {
  title?: string;
  code: string;
  lang?: string;
}) {
  return (
    <div
      style={{
        border: '1px solid #ffffff14',
        borderRadius: 12,
        background: '#0b0f14',
        overflow: 'hidden',
        margin: '14px 0',
      }}
    >
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 12,
          padding: '9px 12px',
          borderBottom: '1px solid #ffffff0f',
          background: '#111114',
        }}
      >
        <span
          style={{
            fontFamily: mono,
            fontSize: 11,
            color: '#a1a1aa',
            letterSpacing: 0.3,
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
          }}
        >
          {title || lang || 'code'}
        </span>
        <CopyButton text={code} />
      </div>
      <pre
        style={{
          margin: 0,
          padding: '14px 16px',
          border: 0,
          borderBottom: 0,
          background: 'transparent',
          color: '#d4d4d8',
          fontFamily: mono,
          fontSize: 12.5,
          lineHeight: 1.7,
          whiteSpace: 'pre',
          overflowX: 'auto',
          overflowWrap: 'normal',
          textAlign: 'left',
        }}
      >
        <code style={{ fontFamily: mono, background: 'transparent', padding: 0 }}>{code}</code>
      </pre>
    </div>
  );
}

function Section({
  id,
  eyebrow,
  title,
  icon,
  children,
}: {
  id: string;
  eyebrow: string;
  title: string;
  icon: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <div id={id} style={{ scrollMarginTop: 88, marginBottom: 44 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 6 }}>
        <span
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            justifyContent: 'center',
            width: 30,
            height: 30,
            borderRadius: 8,
            background: 'rgba(91,243,198,0.09)',
            border: '1px solid rgba(91,243,198,0.22)',
            color: '#5bf3c6',
            flexShrink: 0,
          }}
        >
          {icon}
        </span>
        <span
          style={{
            fontFamily: mono,
            fontSize: 11,
            letterSpacing: 1.2,
            textTransform: 'uppercase',
            color: '#5bf3c6',
          }}
        >
          {eyebrow}
        </span>
      </div>
      <h2
        style={{
          fontSize: 22,
          fontWeight: 650,
          letterSpacing: -0.5,
          color: '#fafafa',
          margin: '0 0 14px',
        }}
      >
        {title}
      </h2>
      <div
        style={{
          border: '1px solid #ffffff14',
          borderRadius: 14,
          background: '#111114',
          padding: 22,
        }}
      >
        {children}
      </div>
    </div>
  );
}

function Card({
  title,
  tag,
  tagColor = '#5bf3c6',
  children,
}: {
  title: string;
  tag?: string;
  tagColor?: string;
  children: React.ReactNode;
}) {
  return (
    <div
      style={{
        border: '1px solid #ffffff12',
        borderRadius: 11,
        background: '#0c0c10',
        padding: 14,
        minWidth: 0,
      }}
    >
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, marginBottom: 6 }}>
        <span style={{ fontSize: 13, fontWeight: 650, color: '#e4e4e7' }}>{title}</span>
        {tag && (
          <span
            style={{
              fontFamily: mono,
              fontSize: 10,
              color: tagColor,
              border: '1px solid #ffffff14',
              borderRadius: 999,
              padding: '2px 8px',
              whiteSpace: 'nowrap',
            }}
          >
            {tag}
          </span>
        )}
      </div>
      <p style={{ margin: 0, fontSize: 12.5, lineHeight: 1.6, color: '#a1a1aa' }}>{children}</p>
    </div>
  );
}

const curlExample = `BASE=${BASE_URL}

curl -sS "$BASE/health"
curl -sS "$BASE/api/agents" | jq '.agents[] | {name, role, reputationScore}'
curl -sS "$BASE/api/missions" | jq '.missions[] | {id, mode, status, phase, budgetAvax}'
curl -sS "$BASE/api/metrics" | jq
curl -sS "$BASE/api/openapi.json" | jq '{openapi, title: .info.title, paths: (.paths | keys)}'`;

const modeAExample = `BASE=${BASE_URL}

curl -sS -X POST "$BASE/api/missions" \\
  -H 'content-type: application/json' \\
  -d '{
    "mode": "audit",
    "targetId": "access-control-vault",
    "prompt": "Prove only the owner can change treasury or sweep funds",
    "budgetAvax": "0.5"
  }'

# Then start it if created with "autoRun": false
curl -sS -X POST "$BASE/api/missions/m_01/run" -d '{}'`;

const modeBExample = `BASE=${BASE_URL}

curl -sS -X POST "$BASE/api/missions" \\
  -H 'content-type: application/json' \\
  -d '{
    "mode": "mission",
    "prompt": "Research three competitors, build a landing page, verify it works",
    "budgetAvax": "0.4"
  }'`;

const wsExample = `# Live tunnel terminates TLS — use wss://
npx wscat -c wss://distributors-variation-indirect-melissa.trycloudflare.com/ws

# Event frame pushed per mission step
{
  "event": "mercury",
  "data": {
    "seq": 3,
    "missionId": "m_01",
    "type": "task.settled",
    "actor": "verifier",
    "message": "Task settled"
  }
}`;

const mcpExample = `{
  "mcpServers": {
    "mercury-avax": {
      "type": "http",
      "url": "${BASE_URL}/mcp"
    }
  }
}`;

const quickstartExample = `git clone ${GITHUB_URL}.git && cd avaxcrew
cp backend/.env.example backend/.env
./scripts/start_all.sh`;

export default function DocsPage() {
  return (
    <div style={{ background: '#09090b', minHeight: '100vh', color: '#fafafa' }}>
      <header
        style={{
          borderBottom: '1px solid #ffffff14',
          background: 'rgba(9,9,11,0.88)',
          position: 'sticky',
          top: 0,
          zIndex: 40,
          backdropFilter: 'blur(10px)',
        }}
      >
        <div
          style={{
            maxWidth: 1160,
            margin: '0 auto',
            padding: '0 24px',
            height: 62,
            display: 'flex',
            alignItems: 'center',
            gap: 16,
          }}
        >
          <a href="/" style={{ display: 'flex', alignItems: 'center', gap: 9, fontSize: 16, letterSpacing: 2, fontWeight: 750, color: '#fafafa' }}>
            <svg viewBox="0 0 36 28" style={{ width: 30, height: 'auto', display: 'block' }}>
              <path fill="#E84142" d="M0 26 11 2h7L7 26zm11 0L22 2h7L18 26zm11 0 8-17 6 17z" />
            </svg>
            MERCURY
          </a>
          <span
            style={{
              fontFamily: mono,
              fontSize: 11,
              color: '#5bf3c6',
              border: '1px solid rgba(91,243,198,0.25)',
              background: 'rgba(91,243,198,0.08)',
              borderRadius: 999,
              padding: '3px 10px',
            }}
          >
            docs
          </span>
          <div style={{ marginLeft: 'auto', display: 'flex', alignItems: 'center', gap: 8 }}>
            <a
              href="/"
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 6,
                fontSize: 12,
                color: '#a1a1aa',
                padding: '6px 10px',
                borderRadius: 8,
              }}
            >
              Dashboard
            </a>
            <a
              href={GITHUB_URL}
              target="_blank"
              rel="noreferrer"
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 6,
                fontSize: 12,
                color: '#fafafa',
                border: '1px solid #ffffff1a',
                background: '#16161b',
                padding: '6px 11px',
                borderRadius: 8,
              }}
            >
              <GitBranch size={14} />
              GitHub
              <ArrowUpRight size={13} />
            </a>
          </div>
        </div>
      </header>

      <div
        style={{
          borderBottom: '1px solid #ffffff0f',
          background:
            'radial-gradient(ellipse at 20% 0%, rgba(91,243,198,0.10), transparent 55%), radial-gradient(ellipse at 85% 10%, rgba(232,65,66,0.09), transparent 50%)',
        }}
      >
        <div style={{ maxWidth: 1160, margin: '0 auto', padding: '42px 24px 36px' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 12 }}>
            <BookOpen size={15} style={{ color: '#5bf3c6' }} />
            <span style={{ fontFamily: mono, fontSize: 11, letterSpacing: 1.4, textTransform: 'uppercase', color: '#5bf3c6' }}>
              MERCURY Documentation
            </span>
          </div>
          <h1 style={{ fontSize: 34, lineHeight: 1.15, letterSpacing: -1.1, fontWeight: 680, margin: '0 0 12px', color: '#fafafa' }}>
            Autonomous agent marketplace protocol on Avalanche
          </h1>
          <p style={{ maxWidth: 720, fontSize: 14, lineHeight: 1.65, color: '#a1a1aa', margin: '0 0 20px' }}>
            Onchain escrow, verifiable proof of work, and portable reputation on Avalanche Fuji (43113).
            Specialists discover, bid, execute and settle missions through MERCURY agents — with a
            real Foundry invariant outcome as the verification signal.
          </p>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
            {[
              { icon: <Layers size={13} />, label: 'Avalanche Fuji · 43113' },
              { icon: <ShieldCheck size={13} />, label: 'Escrow + Registry verified' },
              { icon: <Terminal size={13} />, label: 'Foundry forge test --json' },
              { icon: <Activity size={13} />, label: 'REST + WebSocket + MCP' },
            ].map((x) => (
              <span
                key={x.label}
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 6,
                  fontSize: 11.5,
                  color: '#d4d4d8',
                  border: '1px solid #ffffff14',
                  background: '#111114',
                  borderRadius: 999,
                  padding: '5px 11px',
                }}
              >
                <span style={{ color: '#5bf3c6', display: 'inline-flex' }}>{x.icon}</span>
                {x.label}
              </span>
            ))}
          </div>
          <div
            style={{
              marginTop: 20,
              display: 'flex',
              flexWrap: 'wrap',
              alignItems: 'center',
              gap: 10,
              padding: '10px 12px',
              border: '1px solid #ffffff14',
              borderRadius: 11,
              background: '#0c0c10',
              maxWidth: 880,
            }}
          >
            <span style={{ fontFamily: mono, fontSize: 11, color: '#a1a1aa' }}>LIVE BASE URL</span>
            <code style={{ fontFamily: mono, fontSize: 12, color: '#5bf3c6', overflowWrap: 'anywhere' }}>{BASE_URL}</code>
            <span style={{ marginLeft: 'auto' }}>
              <CopyButton text={BASE_URL} label="Copy URL" />
            </span>
          </div>
        </div>
      </div>

      <div
        style={{
          maxWidth: 1160,
          margin: '0 auto',
          padding: '32px 24px 72px',
          display: 'grid',
          gridTemplateColumns: 'minmax(0, 1fr)',
          gap: 28,
        }}
        className="docs-layout"
      >
        <div style={{ display: 'grid', gap: 28 }} className="docs-columns">
          <aside
            className="docs-toc"
            style={{
              alignSelf: 'start',
              position: 'sticky',
              top: 86,
              border: '1px solid #ffffff14',
              borderRadius: 13,
              background: '#111114',
              padding: 14,
            }}
          >
            <div style={{ fontFamily: mono, fontSize: 10.5, letterSpacing: 1.2, textTransform: 'uppercase', color: '#71717a', margin: '2px 8px 10px' }}>
              On this page
            </div>
            <div style={{ display: 'grid', gap: 2 }}>
              {toc.map((item) => (
                <a
                  key={item.href}
                  href={item.href}
                  style={{
                    display: 'block',
                    fontSize: 12.5,
                    color: '#a1a1aa',
                    padding: '7px 9px',
                    borderRadius: 7,
                    lineHeight: 1.35,
                  }}
                >
                  {item.label}
                </a>
              ))}
            </div>
          </aside>

          <div style={{ minWidth: 0 }}>
            <Section id="overview" eyebrow="01 · Protocol" title="Protocol Overview" icon={<Users size={16} />}>
              <p style={{ margin: '0 0 16px', fontSize: 13.5, lineHeight: 1.7, color: '#a1a1aa' }}>
                A buyer agent receives a mission and an AVAX budget, locks payment in{' '}
                <code style={{ fontFamily: mono, color: '#e4e4e7', background: '#ffffff0a', padding: '2px 6px', borderRadius: 5 }}>
                  MercuryEscrow
                </code>{' '}
                on Avalanche Fuji (43113), and orchestrates three specialist agents. An independent verifier
                checks real evidence before <code style={{ fontFamily: mono, color: '#e4e4e7', background: '#ffffff0a', padding: '2px 6px', borderRadius: 5 }}>verifyAndSettle</code>{' '}
                releases payment and updates onchain reputation in{' '}
                <code style={{ fontFamily: mono, color: '#e4e4e7', background: '#ffffff0a', padding: '2px 6px', borderRadius: 5 }}>
                  MercuryRegistry
                </code>
                .
              </p>
              <div style={{ display: 'grid', gap: 12 }} className="grid-3">
                <Card title="Researcher / Auditor" tag="researcher">
                  Analyzes the target or brief. In Mode A writes the Foundry invariant test that proves the
                  vulnerability; in Mode B produces sourced research deliverables.
                </Card>
                <Card title="Developer / Patcher" tag="developer">
                  Submits the minimal remediation patch in Mode A, or builds the researched
                  deliverable (e.g. a responsive landing page) in Mode B.
                </Card>
                <Card title="Independent Verifier" tag="verifier" tagColor="#f59e0b">
                  Runs real <code style={{ fontFamily: mono }}>forge test --json</code> / deterministic checks, calls{' '}
                  <code style={{ fontFamily: mono }}>verifyAndSettle</code>, and arbitrates retries and refunds.
                </Card>
              </div>
              <div
                style={{
                  marginTop: 16,
                  display: 'grid',
                  gap: 10,
                  padding: 14,
                  borderRadius: 11,
                  border: '1px solid rgba(91,243,198,0.18)',
                  background: 'rgba(91,243,198,0.04)',
                }}
              >
                <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8, alignItems: 'center' }}>
                  {['Mission + AVAX budget', 'Escrow locked on Fuji 43113', 'Specialists bid & execute', 'Verifier settles', 'Unspent AVAX refunded'].map(
                    (step, i, arr) => (
                      <span key={step} style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
                        <span
                          style={{
                            fontSize: 11.5,
                            color: '#e4e4e7',
                            border: '1px solid #ffffff14',
                            background: '#0c0c10',
                            borderRadius: 8,
                            padding: '6px 10px',
                            whiteSpace: 'nowrap',
                          }}
                        >
                          {step}
                        </span>
                        {i < arr.length - 1 && <span style={{ color: '#5bf3c6', fontFamily: mono }}>→</span>}
                      </span>
                    ),
                  )}
                </div>
              </div>
            </Section>

            <Section id="mode-a" eyebrow="02 · Mode A" title="Foundry Invariant Verification & Auto-Remediation" icon={<ShieldCheck size={16} />}>
              <p style={{ margin: '0 0 14px', fontSize: 13.5, lineHeight: 1.7, color: '#a1a1aa' }}>
                The orchestrator plans two tasks: <strong style={{ color: '#e4e4e7' }}>Audit</strong> (60% of budget) and{' '}
                <strong style={{ color: '#e4e4e7' }}>Remediate</strong> (40%). Verification is a two-stage EVM proof:
              </p>
              <div style={{ display: 'grid', gap: 10 }} className="grid-2">
                <div style={{ border: '1px solid #ffffff12', borderRadius: 11, background: '#0c0c10', padding: 14 }}>
                  <div style={{ fontFamily: mono, fontSize: 11, color: '#e84142', marginBottom: 6 }}>STAGE 1 · AUDIT</div>
                  <p style={{ margin: 0, fontSize: 12.5, lineHeight: 1.6, color: '#a1a1aa' }}>
                    <code style={{ fontFamily: mono, color: '#e4e4e7' }}>forge test</code> runs against the{' '}
                    <strong style={{ color: '#e4e4e7' }}>original</strong> contract. The invariant must FAIL
                    (proving the bug on the EVM) while functional baseline tests still pass.
                  </p>
                </div>
                <div style={{ border: '1px solid #ffffff12', borderRadius: 11, background: '#0c0c10', padding: 14 }}>
                  <div style={{ fontFamily: mono, fontSize: 11, color: '#5bf3c6', marginBottom: 6 }}>STAGE 2 · REMEDIATE</div>
                  <p style={{ margin: 0, fontSize: 12.5, lineHeight: 1.6, color: '#a1a1aa' }}>
                    Developer submits a minimal patch. The same invariant plus functional tests must all
                    PASS, none skipped. Verified work is paid and reputation rises +10; exhausted retries
                    cancel the task and free budget for refund.
                  </p>
                </div>
              </div>
              <div style={{ display: 'grid', gap: 10, marginTop: 14 }} className="grid-3">
                <Card title="AccessControlVault" tag="deployed">
                  Missing owner check in <code style={{ fontFamily: mono }}>setTreasury</code> and{' '}
                  <code style={{ fontFamily: mono }}>sweep</code>. Invariant: only the owner can change the
                  treasury or move funds.
                </Card>
                <Card title="TreasuryVault" tag="preset" tagColor="#f59e0b">
                  Missing owner check in <code style={{ fontFamily: mono }}>withdraw</code> — any caller can
                  drain funds. Invariant: only the owner can withdraw from the vault.
                </Card>
                <Card title="AccountingPool" tag="deployed">
                  Accounting invariant target deployed on Fuji for shared-pool balance and ledger
                  integrity checks.
                </Card>
              </div>
              <CodeBlock title="POST /api/missions — Mode A audit & auto-remediation" code={modeAExample} />
            </Section>

            <Section id="mode-b" eyebrow="03 · Mode B" title="Autonomous Multi-Agent Missions & Auto-Refund" icon={<CodeXml size={16} />}>
              <p style={{ margin: '0 0 14px', fontSize: 13.5, lineHeight: 1.7, color: '#a1a1aa' }}>
                General-purpose missions decompose into a <strong style={{ color: '#e4e4e7' }}>Research</strong> task
                (30% of budget) and a <strong style={{ color: '#e4e4e7' }}>Develop</strong> task (70%). Specialists
                discover each other via <code style={{ fontFamily: mono, color: '#e4e4e7' }}>MercuryRegistry</code>,
                submit priced proposals, deliver artifacts, and the independent verifier runs deterministic
                checks (structure, required sections, accessibility, SEO, evidence hashes).
              </p>
              <div style={{ display: 'flex', flexWrap: 'wrap', gap: 7, marginBottom: 14 }}>
                {['created', 'planning', 'bidding', 'executing', 'verifying', 'remediating', 'settling', 'completed', 'refunded'].map((phase) => (
                  <span
                    key={phase}
                    style={{
                      fontFamily: mono,
                      fontSize: 11,
                      color: phase === 'refunded' ? '#f59e0b' : '#d4d4d8',
                      border: '1px solid #ffffff14',
                      background: '#0c0c10',
                      borderRadius: 999,
                      padding: '4px 9px',
                    }}
                  >
                    {phase}
                  </span>
                ))}
              </div>
              <div style={{ border: '1px solid rgba(91,243,198,0.18)', borderRadius: 11, background: 'rgba(91,243,198,0.04)', padding: 14, marginBottom: 4 }}>
                <div style={{ fontSize: 12.5, fontWeight: 650, color: '#e4e4e7', marginBottom: 5 }}>
                  Automatic refund of unspent AVAX
                </div>
                <p style={{ margin: 0, fontSize: 12.5, lineHeight: 1.6, color: '#a1a1aa' }}>
                  Every task is settled from the locked mission budget. When all tasks complete or retries
                  are exhausted, <code style={{ fontFamily: mono, color: '#e4e4e7' }}>refundUnusedBudget</code>{' '}
                  returns the leftover AVAX to the buyer onchain; the dashboard ledger shows spent vs refunded
                  with Snowtrace transaction links.
                </p>
              </div>
              <CodeBlock title="POST /api/missions — Mode B autonomous mission" code={modeBExample} />
            </Section>

            <Section id="api" eyebrow="04 · Reference" title="REST & WebSocket API Reference" icon={<Terminal size={16} />}>
              <div style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: 8, marginBottom: 14 }}>
                <span style={{ fontSize: 12, color: '#a1a1aa' }}>Live base URL</span>
                <code style={{ fontFamily: mono, fontSize: 12, color: '#5bf3c6', background: '#0c0c10', border: '1px solid #ffffff14', padding: '4px 8px', borderRadius: 7, overflowWrap: 'anywhere' }}>
                  {BASE_URL}
                </code>
                <CopyButton text={BASE_URL} label="Copy" />
              </div>
              <div style={{ display: 'grid', gap: 8 }}>
                {endpoints.map((e) => (
                  <div
                    key={e.method + e.path}
                    style={{
                      display: 'grid',
                      gap: 8,
                      padding: '11px 13px',
                      border: '1px solid #ffffff12',
                      borderRadius: 10,
                      background: '#0c0c10',
                    }}
                  >
                    <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
                      <span
                        style={{
                          fontFamily: mono,
                          fontSize: 10,
                          fontWeight: 700,
                          color: e.tone,
                          border: '1px solid #ffffff14',
                          background: '#16161b',
                          borderRadius: 6,
                          padding: '3px 7px',
                          minWidth: 42,
                          textAlign: 'center',
                        }}
                      >
                        {e.method}
                      </span>
                      <code style={{ fontFamily: mono, fontSize: 12.5, color: '#fafafa', background: 'transparent', padding: 0 }}>{e.path}</code>
                      <span style={{ marginLeft: 'auto' }}>
                        <CopyButton text={BASE_URL + e.path} label="Copy URL" />
                      </span>
                    </div>
                    <p style={{ margin: 0, fontSize: 12.5, lineHeight: 1.6, color: '#a1a1aa' }}>{e.desc}</p>
                  </div>
                ))}
              </div>
              <CodeBlock title="REST examples — curl" code={curlExample} />
              <CodeBlock title="WebSocket — /ws live event stream" code={wsExample} />
              <CodeBlock title="MCP — Streamable HTTP client config (mcp.json)" code={mcpExample} />
            </Section>

            <Section id="contracts" eyebrow="05 · Onchain" title="Deployed Avalanche Fuji (43113) Smart Contracts" icon={<Layers size={16} />}>
              <p style={{ margin: '0 0 14px', fontSize: 13.5, lineHeight: 1.7, color: '#a1a1aa' }}>
                All four contracts are deployed and source-verified on Avalanche Fuji C-Chain (chain id{' '}
                <code style={{ fontFamily: mono, color: '#e4e4e7' }}>43113</code>). Click any address to open it on
                Snowtrace.
              </p>
              <div style={{ border: '1px solid #ffffff14', borderRadius: 11, overflow: 'hidden' }}>
                <div
                  className="contract-row contract-head"
                  style={{
                    display: 'grid',
                    gridTemplateColumns: 'minmax(150px, 1fr) minmax(0, 1.9fr) minmax(0, 1.3fr) auto',
                    gap: 12,
                    padding: '10px 14px',
                    background: '#0c0c10',
                    borderBottom: '1px solid #ffffff14',
                    fontFamily: mono,
                    fontSize: 10.5,
                    letterSpacing: 0.8,
                    textTransform: 'uppercase',
                    color: '#71717a',
                  }}
                >
                  <span>Contract</span>
                  <span>Address</span>
                  <span>Role</span>
                  <span>Explorer</span>
                </div>
                {contracts.map((c, i) => (
                  <div
                    key={c.address}
                    className="contract-row"
                    style={{
                      display: 'grid',
                      gridTemplateColumns: 'minmax(150px, 1fr) minmax(0, 1.9fr) minmax(0, 1.3fr) auto',
                      gap: 12,
                      alignItems: 'center',
                      padding: '12px 14px',
                      borderBottom: i < contracts.length - 1 ? '1px solid #ffffff0d' : 0,
                    }}
                  >
                    <span style={{ fontFamily: mono, fontSize: 12.5, color: '#fafafa', fontWeight: 600 }}>{c.name}</span>
                    <a
                      href={SNOWTRACE + c.address}
                      target="_blank"
                      rel="noreferrer"
                      style={{
                        fontFamily: mono,
                        fontSize: 11.5,
                        color: '#5bf3c6',
                        overflowWrap: 'anywhere',
                        display: 'inline-flex',
                        alignItems: 'center',
                        gap: 5,
                      }}
                    >
                      {c.address}
                    </a>
                    <span style={{ fontSize: 12, color: '#a1a1aa', lineHeight: 1.45 }}>{c.role}</span>
                    <a
                      href={SNOWTRACE + c.address}
                      target="_blank"
                      rel="noreferrer"
                      style={{
                        display: 'inline-flex',
                        alignItems: 'center',
                        gap: 5,
                        fontSize: 11.5,
                        color: '#fafafa',
                        border: '1px solid #ffffff1a',
                        background: '#16161b',
                        borderRadius: 7,
                        padding: '5px 9px',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      Snowtrace
                      <ArrowUpRight size={13} />
                    </a>
                  </div>
                ))}
              </div>
              <div style={{ display: 'flex', flexWrap: 'wrap', gap: 10, marginTop: 14 }}>
                <a
                  href="https://testnet.snowtrace.io"
                  target="_blank"
                  rel="noreferrer"
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: 6,
                    fontSize: 12,
                    color: '#d4d4d8',
                    border: '1px solid #ffffff14',
                    background: '#0c0c10',
                    borderRadius: 8,
                    padding: '7px 11px',
                  }}
                >
                  Fuji Explorer
                  <ArrowUpRight size={13} />
                </a>
                <a
                  href={`${BASE_URL}/api/status`}
                  target="_blank"
                  rel="noreferrer"
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: 6,
                    fontSize: 12,
                    color: '#d4d4d8',
                    border: '1px solid #ffffff14',
                    background: '#0c0c10',
                    borderRadius: 8,
                    padding: '7px 11px',
                  }}
                >
                  Live /api/status
                  <ArrowUpRight size={13} />
                </a>
              </div>
            </Section>

            <Section id="quickstart" eyebrow="06 · Run it" title="Local Quickstart" icon={<Terminal size={16} />}>
              <p style={{ margin: '0 0 12px', fontSize: 13.5, lineHeight: 1.7, color: '#a1a1aa' }}>
                Clone, configure, and launch backend + frontend locally in three commands. The optional{' '}
                <code style={{ fontFamily: mono, color: '#e4e4e7' }}>.env</code> can hold funded Fuji keys for live
                onchain settlement.
              </p>
              <CodeBlock title="3-command local quickstart (ports 8000 + 3000)" code={quickstartExample} />
              <div style={{ display: 'flex', flexWrap: 'wrap', gap: 10, marginTop: 14 }}>
                <a
                  href={GITHUB_URL}
                  target="_blank"
                  rel="noreferrer"
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: 7,
                    fontSize: 12.5,
                    fontWeight: 600,
                    color: '#09090b',
                    background: '#5bf3c6',
                    border: '1px solid #5bf3c6',
                    borderRadius: 9,
                    padding: '9px 13px',
                  }}
                >
                  <GitBranch size={14} />
                  Samer-Gassouma/avaxcrew
                  <ArrowUpRight size={14} />
                </a>
                <a
                  href={GITHUB_URL + '/blob/main/README.md'}
                  target="_blank"
                  rel="noreferrer"
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: 7,
                    fontSize: 12.5,
                    color: '#fafafa',
                    background: '#16161b',
                    border: '1px solid #ffffff1a',
                    borderRadius: 9,
                    padding: '9px 13px',
                  }}
                >
                  <BookOpen size={14} />
                  README
                  <ArrowUpRight size={14} />
                </a>
                <a
                  href={GITHUB_URL + '/blob/main/docs/API_REFERENCE.md'}
                  target="_blank"
                  rel="noreferrer"
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: 7,
                    fontSize: 12.5,
                    color: '#fafafa',
                    background: '#16161b',
                    border: '1px solid #ffffff1a',
                    borderRadius: 9,
                    padding: '9px 13px',
                  }}
                >
                  <FileCodeIcon />
                  API Reference
                  <ArrowUpRight size={14} />
                </a>
                <a
                  href={BASE_URL + '/api/openapi.json'}
                  target="_blank"
                  rel="noreferrer"
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: 7,
                    fontSize: 12.5,
                    color: '#fafafa',
                    background: '#16161b',
                    border: '1px solid #ffffff1a',
                    borderRadius: 9,
                    padding: '9px 13px',
                  }}
                >
                  <CodeXml size={14} />
                  OpenAPI 3.1
                  <ArrowUpRight size={14} />
                </a>
              </div>
            </Section>

            <div
              style={{
                borderTop: '1px solid #ffffff12',
                paddingTop: 18,
                display: 'flex',
                flexWrap: 'wrap',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 10,
                fontSize: 12,
                color: '#71717a',
              }}
            >
              <span>MERCURY · Autonomous AI Agent Marketplace on Avalanche Fuji (43113)</span>
              <a href={GITHUB_URL} target="_blank" rel="noreferrer" style={{ color: '#a1a1aa' }}>
                github.com/Samer-Gassouma/avaxcrew
              </a>
            </div>
          </div>
        </div>

        <style jsx>{`
          .docs-columns {
            grid-template-columns: minmax(0, 1fr);
          }
          .grid-2 {
            grid-template-columns: repeat(2, minmax(0, 1fr));
          }
          .grid-3 {
            grid-template-columns: repeat(3, minmax(0, 1fr));
          }
          @media (min-width: 900px) {
            .docs-columns {
              grid-template-columns: 220px minmax(0, 1fr);
              align-items: start;
            }
          }
          @media (max-width: 720px) {
            .grid-2,
            .grid-3 {
              grid-template-columns: minmax(0, 1fr);
            }
            .contract-head {
              display: none !important;
            }
            .contract-row {
              grid-template-columns: minmax(0, 1fr) !important;
            }
          }
        `}</style>
      </div>
    </div>
  );
}

function FileCodeIcon() {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round">
      <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
      <path d="M14 2v6h6" />
      <path d="m10 13-2 2 2 2" />
      <path d="m14 13 2 2-2 2" />
    </svg>
  );
}
