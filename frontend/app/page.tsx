'use client';
import { sources } from './targets';
import { useState, useEffect } from 'react';
import {
  Activity,
  ArrowUpRight,
  Copy,
  ShieldCheck,
  Search,
  CodeXml,
  Wallet,
  Layers,
  Terminal,
  Radio,
  BookOpen,
  GitBranch,
  CircleDollarSign,
  Users,
  FileCode,
} from 'lucide-react';
import type {
  Mission,
  AgentInfo,
  MercuryEvent,
  MissionPreset,
  PresetTarget,
} from '../../shared/types';
import { MissionLauncher } from './components/MissionLauncher';
import { WorkflowPipeline, WorkflowPipelineLegend } from './components/WorkflowPipeline';
import { ConnectionStatus } from './components/ConnectionStatus';
import { TxPill } from './components/TxPill';
type Run = Mission & { events: MercuryEvent[]; simulated: boolean };
const base = (process.env.NEXT_PUBLIC_API_URL || 'http://localhost:8000').replace(/\/$/, '');
async function api(path: string, options?: RequestInit) {
  const r = await fetch(base + '/api/' + path, { signal: AbortSignal.timeout(12000), ...options });
  const data = await r.json();
  if (!r.ok) throw Error(data.error?.message || r.statusText);
  return data;
}
const fujiContracts = [
  { name: 'MercuryRegistry', address: '0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6' },
  { name: 'MercuryEscrow', address: '0xa40Eba23edafa19122d79A25C8b655D82d3AFA33' },
  { name: 'AccessControlVault', address: '0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37' },
  { name: 'AccountingPool', address: '0x6555962A703471eDc170a7b4537F4BCb2907c775' },
];
const waking = 'Waking backend...';
function linked(text = '') {
  return text.split(/\b(0x[a-fA-F0-9]{64}|0x[a-fA-F0-9]{40})\b/g).map((part, i) =>
    i % 2 ? (
      <a key={i} target="_blank" rel="noreferrer"
        href={`https://testnet.snowtrace.io/${part.length === 66 ? 'tx' : 'address'}/${part}`}>
        {part}
      </a>
    ) : part,
  );
}
const briefs = [
  'Compare Avalanche lending markets and build a yield risk matrix with sources.',
];

const presetTargets: PresetTarget[] = [
  {
    id: 'vuln-vault',
    name: 'VulnVault',
    contractName: 'VulnVault',
    file: 'VulnVault.sol',
    knownIssue: 'Reentrancy in withdraw()',
    invariant: 'Balances are zeroed before transferring funds',
    source: sources[0],
  },
  {
    id: 'access-control-vault',
    name: 'AccessControlVault',
    contractName: 'AccessControlVault',
    file: 'AccessControlVault.sol',
    knownIssue: 'setTreasury and sweep have no owner check',
    invariant: 'Only the owner can change the treasury or move funds',
    source: sources[1],
  },
  {
    id: 'treasury-vault',
    name: 'TreasuryVault',
    contractName: 'TreasuryVault',
    file: 'TreasuryVault.sol',
    knownIssue: 'withdraw() has no owner check',
    invariant: 'Only the owner can withdraw funds from the vault',
    source: sources[2],
  },
];

const missionPresets: MissionPreset[] = [
  {
    id: 'audit-access-control',
    mode: 'audit',
    title: 'AccessControlVault audit',
    prompt: 'Audit and remediate this contract: prove only the owner can change treasury or sweep funds.',
    budgetAvax: '0.5',
    targetId: 'access-control-vault',
  },
  {
    id: 'audit-treasury',
    mode: 'audit',
    title: 'TreasuryVault audit',
    prompt: 'Audit and remediate this contract: prove only the owner can withdraw funds.',
    budgetAvax: '0.5',
    targetId: 'treasury-vault',
  },
  {
    id: 'audit-vuln-vault',
    mode: 'audit',
    title: 'VulnVault audit',
    prompt: 'Audit and remediate this contract: fix the reentrancy in withdraw().',
    budgetAvax: '0.5',
    targetId: 'vuln-vault',
  },
  {
    id: 'mission-yield-matrix',
    mode: 'mission',
    title: 'Yield risk matrix',
    prompt: briefs[0],
    budgetAvax: '0.5',
  },
];

const presets = { targets: presetTargets, missions: missionPresets };
function verdict(m: Run) {
  const checks = [
    ...m.events.filter((e) => e.type === 'verification.completed').map((e) => e.data?.passed),
    ...m.tasks.flatMap((t) => t.verifications.map((v) => v.passed)),
  ];
  return checks.includes(false)
    ? 'Failed'
    : checks.includes(true) && m.phase === 'completed'
      ? 'Verified'
      : 'Pending';
}
const tone = (s: string) => (s === 'Verified' ? 'good' : s === 'Failed' ? 'bad' : 'wait');
function Workbench({ m, events, live }: { m?: Run; events: MercuryEvent[]; live: boolean }) {
  const [tab, select] = useState(0);
  const audit = m?.mode !== 'mission';
  const done = m?.phase === 'completed',
    failed = m && ['error', 'refunded'].includes(m.phase);
  const phaseOrder: Mission['phase'][] = [
    'created',
    'planning',
    'bidding',
    'executing',
    'verifying',
    'remediating',
    'settling',
    'completed',
    'refunded',
    'error',
  ];
  const stage = m
    ? Math.min(Math.max(Math.floor((phaseOrder.indexOf(m.phase) / phaseOrder.length) * 5), 0), 4)
    : 0;
  const files = m?.tasks.flatMap((t) => t.deliverables) || [];
  const logs = m?.tasks.flatMap((t) => t.verifications) || [];
  return (
    <section>
      <h2>
        <GitBranch />
        Execution workbench
        <small className={done ? 'good' : failed ? 'bad' : m ? 'wait' : ''}>
          {m?.phase || 'Idle'}
        </small>
      </h2>
      <div className="hero mission-hero">
        <div className="mission-hero-head">
          <div>
            <b>{audit ? 'Smart-Contract Invariant Verification & Auto-Patch' : 'Autonomous Startup Launch'}</b>
            <p>
              {m
                ? `Budget ${m.budgetAvax} AVAX · Phase ${m.phase}`
                : 'Launch a mission or select one from the ledger'}
            </p>
          </div>
        </div>
        <WorkflowPipeline currentStage={stage} />
        <WorkflowPipelineLegend />
      </div>
      {m && (
        <p>
          {m.id} · {m.simulated ? 'Simulated execution · ' : ''}
          {linked(m.error || m.title)}
        </p>
      )}
      <nav>
        {[
          audit ? 'Solidity diff' : 'Deliverables',
          audit ? 'Foundry log' : 'Verification',
          'Event feed',
        ].map((s, i) => {
          const Icon = [FileCode, Terminal, Radio][i];
          return (
            <button key={s} onClick={() => select(i)} aria-pressed={tab === i}>
              <Icon />
              {s}
            </button>
          );
        })}
      </nav>
      <article className="workbench-panel">
        {tab === 2 ? (
          <>
            <header>{live ? 'WebSocket connected' : 'Polling fallback'}</header>
            {events.map((e) => (
              <div key={e.seq} className="event-row">
                <pre>
                  {new Date(e.timestamp).toLocaleTimeString()} {e.type} {linked(e.message)}
                </pre>
                {e.chain?.txHash && (
                  <TxPill
                    hash={e.chain.txHash}
                    blockNumber={e.chain.blockNumber}
                    size="sm"
                    variant="success"
                  />
                )}
              </div>
            ))}
          </>
        ) : tab === 1 ? (
          <>
            {!logs.length && <header>No verification log received</header>}
            {logs.map((v, i) => (
              <pre key={i} className={v.passed ? 'good' : 'bad'}>
                {linked(v.command)} · {v.passed ? 'PASS' : 'FAIL'}
                {'\n'}
                {linked(v.output)}
              </pre>
            ))}
            {events
              .filter((e) => e.type.startsWith('verification'))
              .map((e) => (
                <pre key={e.seq}>
                  {linked(e.message)} {String(e.data?.passed ?? '')}
                </pre>
              ))}
          </>
        ) : files.length ? (
          files.map((f, i) => (
            <div key={i}>
              <header>{linked(f.title)}</header>
              <pre>
                {f.content.split('\n').map((line, j) => (
                  <span
                    key={j}
                    className={
                      line.startsWith('+') ? 'added' : line.startsWith('-') ? 'removed' : ''
                    }
                  >
                    {line
                      .split(/\b(function|contract|external|public|uint256|require)\b/)
                      .map((w, k) => (k % 2 ? <strong key={k}>{w}</strong> : linked(w)))}
                    {'\n'}
                  </span>
                ))}
              </pre>
            </div>
          ))
        ) : (
          <div className="empty">
            <FileCode />
            <h3>{m ? 'Awaiting deliverables' : 'No mission selected'}</h3>
            {m
              ? 'Evidence will appear here as tasks complete.'
              : 'Launch a mission or select one from the ledger.'}
          </div>
        )}
      </article>
    </section>
  );
}
function Agent({ name, a, index }: { name: string; a?: AgentInfo; index: number }) {
  const [state, set] = useState('');
  const Icon = [Search, CodeXml, ShieldCheck, BookOpen][index];
  return (
    <section>
      <h2>
        <Icon />
        {name}
      </h2>
      <div className="wallet">
        {a ? (
          <>
            <a
              href={'https://testnet.snowtrace.io/address/' + a.address}
              target="_blank"
              rel="noreferrer"
            >
              {short(a.address)} <ArrowUpRight />
            </a>
            <button
              aria-label={'Copy ' + name + ' wallet'}
              onClick={async () => {
                try {
                  await navigator.clipboard.writeText(a.address);
                  set('Copied');
                } catch {
                  set(a.address);
                }
                setTimeout(() => set(''), 3000);
              }}
            >
              {state || <Copy />}
            </button>
          </>
        ) : (
          'Wallet unavailable'
        )}
      </div>
      {['Reputation', 'Completed jobs', 'Earned'].map((x, i) => (
        <footer key={x}>
          {x}
          <code>
            {[a?.reputationScore, a?.completedJobs, a?.totalEarnedAvax][i] ?? '—'}
            {i === 2 ? ' AVAX' : ''}
          </code>
        </footer>
      ))}
    </section>
  );
}
const short = (s: string) => s.slice(0, 7) + '…' + s.slice(-5);
export default function Page() {
  const [runs, update] = useState<Run[]>([]),
    [agents, list] = useState<AgentInfo[]>([]),
    [id, open] = useState(''),
    [health, ping] = useState(waking),
    [live, connect] = useState(false),
    [wsState, setWsState] = useState<
      'connecting' | 'connected' | 'disconnected' | 'reconnecting' | 'demo'
    >('connecting'),
    [stream, push] = useState<MercuryEvent[]>([]),
    [loaded, ready] = useState(false),
    [network, syncNetwork] = useState<{
      chainId: number;
      blockNumber: number | null;
      forgeReady: boolean;
    }>({ chainId: 43113, blockNumber: null, forgeReady: false });
  useEffect(() => {
    let closed = false,
      ws: WebSocket,
      timer: number,
      poll: number;
    async function refresh() {
      await Promise.allSettled([
        api('missions')
          .then((d) => {
            update(d.missions);
            ready(true);
          })
          .catch(() => ready(false)),
        api('agents').then((d) => list(d.agents)),
      ]);
      if (!closed) poll = window.setTimeout(refresh, 2500);
    }
    let statusLoaded = false;
    function check() {
      if (!statusLoaded) {
        api('status').then((d) => {
          if (closed) return;
          statusLoaded = Boolean(d.registryAddress && d.escrowAddress);
        }).catch(() => {});
      }
      const start = performance.now();
      fetch(base + '/health', { signal: AbortSignal.timeout(12000), cache: 'no-store' })
        .then(async (r) => {
          if (!r.ok) throw Error(r.statusText);
          return r.json();
        })
        .then((d) => {
          if (closed) return;
          ping(d.ok ? 'Online · ' + Math.round(performance.now() - start) + ' ms' : 'Degraded');
          syncNetwork({
            chainId: Number(d.chainId ?? d.chain_id ?? 43113),
            blockNumber: typeof d.blockNumber === 'number' ? d.blockNumber : null,
            forgeReady: Boolean(d.forgeAvailable ?? d.forge_available),
          });
        })
        .catch(() => {
          if (closed) return;
          ping(waking);
          syncNetwork((old) => ({ ...old, blockNumber: null, forgeReady: false }));
        });
    }
    function start() {
      if (closed) return;
      ws = new WebSocket(base.replace(/^http/, 'ws') + '/ws');
      setWsState((old) => (old === 'disconnected' || old === 'reconnecting' ? 'reconnecting' : 'connecting'));
      ws.onopen = () => {
        connect(true);
        setWsState('connected');
      };
      ws.onmessage = (e) => {
        const msg = JSON.parse(e.data);
        if (msg.event === 'mercury') push((old) => [...old.slice(-299), msg.data]);
      };
      ws.onerror = () => {
        connect(false);
        if (!closed) setWsState('reconnecting');
      };
      ws.onclose = () => {
        connect(false);
        if (!closed) {
          setWsState('reconnecting');
          timer = window.setTimeout(start, 4000);
        }
      };
    }
    refresh();
    check();
    start();
    const interval = setInterval(check, 15000);
    return () => {
      closed = true;
      ws.close();
      clearInterval(interval);
      clearTimeout(timer);
      clearTimeout(poll);
    };
  }, [id]);
  const m = id ? runs.find((r) => r.id === id) : runs[0];
  const events = Array.from(
    new Map(
      [...stream.filter((e) => e.missionId === m?.id), ...(m?.events || [])].map((e) => [e.seq, e]),
    ).values(),
  ).sort((a, b) => a.seq - b.seq);
  const settled = runs.filter((r) => r.phase === 'completed');
  const judged = runs.filter((r) => verdict(r) !== 'Pending');
  const metrics = [
    runs.length,
    runs
      .filter((r) => !['completed', 'error', 'refunded'].includes(r.phase))
      .reduce((s, r) => s + Number(r.budgetAvax), 0)
      .toLocaleString('en-US', { maximumFractionDigits: 8 }),
    judged.length
      ? Math.round((judged.filter((r) => verdict(r) === 'Verified').length * 100) / judged.length) +
        '%'
      : '—',
    settled.length,
  ];
  return (
    <>
      <div className="bar">
        <main>
          <div className="logo">
            <svg viewBox="0 0 36 28">
              <path fill="#E84142" d="M0 26 11 2h7L7 26zm11 0L22 2h7L18 26zm11 0 8-17 6 17z" />
            </svg>
            MERCURY
          </div>
          <div className="network-pill" role="status" aria-label="Live network status">
            <span className="dot" />
            Avalanche Fuji ({network.chainId})
            <span className="sep" />
            Block <code>{network.blockNumber ?? '—'}</code>
            <span className="sep" />
            <span className={network.forgeReady ? 'good' : 'wait'}>
              {network.forgeReady ? 'Foundry Ready' : 'Sim'}
            </span>
          </div>
          <ConnectionStatus state={wsState} />
          <span role="status" className={health.startsWith('Online') ? 'connection good' : 'connection wait'}>
            <Activity /> {health}
            {health !== waking && (live ? ' · WebSocket live' : ' · Polling')}
          </span>
        </main>
      </div>
      <main>
        <h1>Mission control</h1>
        <div className="metrics">
          {['Missions', 'Escrowed AVAX', 'Verified rate', 'Settlements'].map((s, i) => {
            const Icon = [Layers, Wallet, ShieldCheck, CircleDollarSign][i];
            return (
              <div key={s}>
                <Icon />
                {s}
                <code>{loaded ? metrics[i] : '—'}</code>
              </div>
            );
          })}
        </div>
        <div className="dashboard-grid">
          <MissionLauncher presets={presets} open={(selection) => open(selection.missionId)} />
          <Workbench m={m} events={events} live={live} />
        </div>
        <h2>
          <Users />
          Specialist directory
        </h2>
        <div className="agents">
          {['Auditor', 'Patcher', 'Verifier', 'Researcher'].map((name, i) => (
            <Agent
              key={name}
              name={name}
              index={i}
              a={
                agents.find((a) => a.role.toLowerCase() === name.toLowerCase()) ||
                agents.find((a) => a.role.toLowerCase() === ['researcher', 'developer'][i])
              }
            />
          ))}
        </div>
        <h2>
          <Layers />
          Protocol / Contracts
        </h2>
        <section className="contracts">
          {fujiContracts.map((c) => (
            <a
              key={c.address}
              className="contract"
              href={'https://testnet.snowtrace.io/address/' + c.address}
              target="_blank"
              rel="noreferrer"
            >
              <div className="contract-title">
                <span>{c.name}</span>
                <ArrowUpRight />
              </div>
              <code>{c.address}</code>
              <div className="contract-meta">
                <span className="dot" />
                Live
                <span className="network">Avalanche Fuji · 43113</span>
              </div>
            </a>
          ))}
        </section>
        <h2>
          <Layers />
          Escrow & settlement ledger
        </h2>
        <section className="ledger">
          <table>
            <thead>
              <tr>
                {[
                  'Mission ID',
                  'Mode',
                  'Payout · AVAX',
                  'Verification',
                  'Status',
                  'Fuji transactions',
                ].map((x) => (
                  <th key={x}>{x}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {runs.map((r) => (
                <tr key={r.id}>
                  <td>
                    <button
                      onClick={() => {
                        open(r.id);
                        document.querySelector('.grid')?.scrollIntoView();
                      }}
                    >
                      {r.id}
                    </button>
                  </td>
                  <td>
                    <aside>{r.mode}</aside>
                  </td>
                  <td>{r.result?.spentAvax ?? '—'}</td>
                  <td className={tone(verdict(r))}>{verdict(r)}</td>
                  <td>{r.phase}</td>
                  <td>
                    {r.ledger.map((l) =>
                      l.blockNumber == null ? (
                        <aside key={l.txHash}>Simulated</aside>
                      ) : (
                        <TxPill
                          key={l.txHash}
                          hash={l.txHash}
                          blockNumber={l.blockNumber}
                          size="sm"
                          variant="success"
                        />
                      ),
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          {!runs.length && (
            <div className="blank">{loaded ? 'No transactions yet' : health === waking ? waking : 'Loading ledger...'}</div>
          )}
        </section>
      </main>
    </>
  );
}
