'use client';
import { sources } from '../targets';
import { useState, useEffect } from 'react';
import {
  Activity,
  ArrowUpRight,
  Copy,
  Check,
  ShieldCheck,
  Search,
  CodeXml,
  Wallet,
  Layers,
  Terminal,
  Radio,
  BookOpen,
  SlidersHorizontal,
  GitBranch,
  CircleDollarSign,
  Play,
  Users,
  FileCode,
  WifiOff,
  RefreshCw,
} from 'lucide-react';
import type {
  Mission,
  AgentInfo,
  MercuryEvent,
  MissionPreset,
  PresetTarget,
} from '../../../shared/types';
import OnChainProofModal from '../../src/components/OnChainProofModal';
import { MissionLauncher } from '../components/MissionLauncher';
import { WorkflowPipeline, WorkflowPipelineLegend } from '../components/WorkflowPipeline';
import { ConnectionStatus } from '../components/ConnectionStatus';
import { TxPill } from '../components/TxPill';
type Run = Mission & { events: MercuryEvent[]; simulated: boolean };
const base = (process.env.NEXT_PUBLIC_API_URL || 'http://localhost:8000').replace(/\/$/, '');
async function api(path: string, options?: RequestInit) {
  const r = await fetch(base + '/api/' + path, { signal: AbortSignal.timeout(12000), ...options });
  const data = await r.json();
  if (!r.ok) throw Error(data.error?.message || r.statusText);
  return data;
}
const contracts = ['VulnVault', 'AccessControlVault', 'TreasuryVault'];
const fujiRegistry = '0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6';
const fujiEscrow = '0xa40Eba23edafa19122d79A25C8b655D82d3AFA33';
const fujiContracts = [
  { name: 'MercuryRegistry', address: fujiRegistry },
  { name: 'MercuryEscrow', address: fujiEscrow },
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
function Launcher({ open }: { open: (id: string) => void }) {
  const [mode, setMode] = useState(0),
    [value, edit] = useState(sources[0]),
    [busy, setBusy] = useState(false),
    [error, fail] = useState(''),
    [budget, bid] = useState('0.5'),
    [auth, authorize] = useState(false);
  const choices = [...sources, ...briefs];
  const demos = [
    {
      id: 'access-control-vault',
      key: 'A',
      label: 'AccessControlVault Audit',
      mode: 0,
      value: sources[1],
      budget: '0.5',
    },
    {
      id: 'treasury-vault',
      key: 'A',
      label: 'TreasuryVault Audit',
      mode: 0,
      value: sources[2],
      budget: '0.5',
    },
    {
      id: 'yield-matrix',
      key: 'B',
      label: 'Autonomous Research Mission',
      mode: 1,
      value: briefs[0],
      budget: '0.4',
    },
  ];
  async function run(
    nextMode: number,
    nextValue: string,
    nextBudget: string,
    token?: FormDataEntryValue | null,
  ) {
    setBusy(true);
    fail('');
    try {
      const data = await api('missions', {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json',
          ...(token ? { Authorization: 'Bearer ' + token } : {}),
        },
        body: JSON.stringify({
          mode: nextMode ? 'mission' : 'audit',
          budgetAvax: nextBudget,
          prompt: nextMode ? nextValue : 'Audit and remediate this contract:\n' + nextValue,
          ...(!nextMode && {
            title: contracts[sources.indexOf(nextValue)] || 'Custom contract',
            source: nextValue,
          }),
        }),
      });
      open(data.missionId);
    } catch (e) {
      fail(String(e));
      if (/authorization/i.test(String(e))) authorize(true);
    } finally {
      setBusy(false);
    }
  }
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        run(mode, value, budget, new FormData(e.currentTarget).get('token'));
      }}
    >
      <h2>
        <SlidersHorizontal />
        Mission launcher
      </h2>
      <div className="presets" role="group" aria-label="Judge demo presets">
        <span>Judge demo</span>
        {demos.map((p) => (
          <button
            type="button"
            key={p.id}
            disabled={busy}
            aria-pressed={mode === p.mode && value === p.value && budget === p.budget}
            aria-label={`Mode ${p.key}: ${p.label} — prefill and launch`}
            title="Prefills the form and launches a live run"
            onClick={(e) => {
              setMode(p.mode);
              edit(p.value);
              bid(p.budget);
              const form = e.currentTarget.form;
              run(p.mode, p.value, p.budget, form ? new FormData(form).get('token') : null);
            }}
          >
            <b>{p.key}</b>
            {p.label}
          </button>
        ))}
      </div>
      <div className="switch">
        {['Contract audit', 'Universal'].map((x, i) => (
          <button
            type="button"
            key={x}
            aria-pressed={mode === i}
            onClick={() => {
              setMode(i);
              edit(i ? briefs[0] : sources[0]);
            }}
          >
            <b>{i ? 'B' : 'A'}</b>
            {x}
          </button>
        ))}
      </div>
      <p>
        {mode
          ? 'Autonomous research, development and verification'
          : 'Smart contract audit & auto-remediation'}
      </p>
      <label>Quick presets</label>
      <div className="chips">
        {[...contracts, 'B · Yield matrix'].map(
          (name, i) => (
            <button
              type="button"
              key={name}
              aria-pressed={value === choices[i]}
              onClick={() => {
                setMode(i < contracts.length ? 0 : 1);
                edit(choices[i]);
                fail('');
              }}
            >
              {name}
            </button>
          ),
        )}
      </div>
      <label htmlFor="brief">{mode ? 'Mission brief' : 'Solidity source'}</label>
      <textarea
        id="brief"
        required
        spellCheck={false}
        value={value}
        onChange={(e) => edit(e.target.value)}
      />
      <label htmlFor="budget">Bounty</label>
      <div className="amount">
        <input
          id="budget"
          required
          pattern="[0-9]+([.][0-9]{1,18})?"
          inputMode="decimal"
          value={budget}
          onChange={(e) => bid(e.target.value)}
        />
        AVAX
      </div>
      {auth && <input required name="token" type="password" placeholder="Payment token" />}
      {error && <p role="alert">{linked(error)}</p>}
      <button className="launch" disabled={busy || !value.trim() || !(Number(budget) > 0)}>
        <Play fill="currentColor" />
        {busy ? 'Launching…' : 'Launch Mission'}
      </button>
    </form>
  );
}
function verdict(m: Run) {
  const status = (m as Run & { status?: string }).status;
  const checks = [
    ...m.events.filter((e) => e.type === 'verification.completed').map((e) => e.data?.passed),
    ...m.tasks.flatMap((t) => t.verifications.map((v) => v.passed)),
  ];
  if (
    m.phase === 'error' ||
    status === 'error' ||
    status === 'failed' ||
    checks.includes(false)
  )
    return 'Failed';
  if (
    m.phase === 'completed' ||
    m.phase === 'refunded' ||
    status === 'settled' ||
    status === 'completed' ||
    checks.includes(true)
  )
    return 'Passed';
  return 'Pending';
}
const tone = (s: string) =>
  s === 'Verified' || s === 'Passed' ? 'good' : s === 'Failed' ? 'bad' : 'wait';
const avax = (v?: string | null) => (v == null ? '—' : v + ' AVAX');
function Proof({ m, registry, escrow }: { m?: Run; registry: string; escrow: string }) {
  const forge = (m?.tasks.flatMap((t) => t.verifications) || []).filter((v) => v.kind === 'forge');
  const failed = forge.some((v) => !v.passed);
  const status = !m
    ? 'Awaiting'
    : failed
      ? 'Failed'
      : forge.length
        ? 'Verified'
        : m.phase === 'completed'
          ? 'Not run'
          : 'Pending';
  const spent = Number(m?.result?.spentAvax ?? 0);
  const refunded = Number(m?.result?.refundedAvax ?? 0);
  const total = spent + refunded;
  const hash = forge.at(-1)?.verificationHash;
  const share = (v: number) => (total ? `${(v / total) * 100}%` : 0);
  return (
    <div className="proof">
      <header>
        <ShieldCheck />
        Foundry verification proof
        <small className={tone(status)}>{status}</small>
      </header>
      <div className="proof-grid">
        <div>
          <span>Forge runs</span>
          <code>
            {forge.length ? `${forge.filter((v) => v.passed).length}/${forge.length} passed` : '—'}
          </code>
        </div>
        <div>
          <span>Spent</span>
          <code>{avax(m?.result?.spentAvax)}</code>
        </div>
        <div>
          <span>Refunded</span>
          <code>{avax(m?.result?.refundedAvax)}</code>
        </div>
      </div>
      <div
        className="proof-bar"
        role="img"
        aria-label={`Escrow breakdown: ${spent} AVAX spent, ${refunded} AVAX refunded`}
      >
        <span className="spent" style={{ width: share(spent) }} />
        <span className="refunded" style={{ width: share(refunded) }} />
      </div>
      {hash && (
        <p className="proof-hash">
          Verification hash <code>{short(hash)}</code>
        </p>
      )}
      <div className="proof-links">
        <a href={'https://testnet.snowtrace.io/address/' + escrow} target="_blank" rel="noreferrer">
          Escrow <code>{short(escrow)}</code>
          <ArrowUpRight />
        </a>
        <a
          href={'https://testnet.snowtrace.io/address/' + registry}
          target="_blank"
          rel="noreferrer"
        >
          Registry <code>{short(registry)}</code>
          <ArrowUpRight />
        </a>
      </div>
    </div>
  );
}
function Workbench({
  m,
  events,
  live,
  registry,
  escrow,
}: {
  m?: Run;
  events: MercuryEvent[];
  live: boolean;
  registry: string;
  escrow: string;
}) {
  const [tab, select] = useState(0);
  const audit = m?.mode !== 'mission';
  const times = [
    m?.createdAt,
    ...[1, 2].map(
      (n) => events.find((e) => e.taskId === n && e.type === 'task.started')?.timestamp,
    ),
    events.find((e) => e.taskId === 2 && e.type === 'verification.completed')?.timestamp,
    m?.ledger.at(-1)?.timestamp,
  ];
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
  const current = done
    ? 5
    : m?.phase === 'settling'
      ? 4
      : m?.phase === 'verifying' && times[2]
        ? 3
        : times[2]
          ? 2
          : times[1]
            ? 1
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
      <div className="pipeline">
        {[
          'Escrow funded',
          audit ? 'Auditor' : 'Researcher',
          audit ? 'Patcher' : 'Developer',
          'Independent verifier',
          'Fuji settlement',
        ].map((s, i) => {
          const Icon = i < current ? Check : [Wallet, Search, CodeXml, ShieldCheck, Layers][i];
          return (
            <div
              key={s}
              className={i < current ? 'good' : m && current === i ? (failed ? 'bad' : 'wait') : ''}
            >
              <i>
                <Icon />
              </i>
              {s}
              <time>{times[i] ? new Date(times[i]!).toLocaleTimeString('en-GB') : '—'}</time>
            </div>
          );
        })}
      </div>
      {m && (
        <p>
          {m.id} · {m.simulated ? 'Simulated execution · ' : ''}
          {linked(m.error || m.title)}
        </p>
      )}
      <Proof m={m} registry={registry} escrow={escrow} />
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
    [proofOpen, setProofOpen] = useState(false),
    [live, connect] = useState(false),
    [wsState, setWsState] = useState<
      'connecting' | 'connected' | 'disconnected' | 'reconnecting' | 'demo'
    >('connecting'),
    [stream, push] = useState<MercuryEvent[]>([]),
    [loaded, ready] = useState(false),
    [offline, reconnect] = useState(false),
    [attempt, retry] = useState(0),
    [network, syncNetwork] = useState<{
      chainId: number;
      blockNumber: number | null;
      forgeReady: boolean;
      registryAddress: string;
      escrowAddress: string;
    }>({
      chainId: 43113,
      blockNumber: null,
      forgeReady: false,
      registryAddress: fujiRegistry,
      escrowAddress: fujiEscrow,
    });
  useEffect(() => {
    let closed = false,
      ws: WebSocket,
      timer: number,
      poll: number;
    async function refresh() {
      const [missions, agents] = await Promise.allSettled([api('missions'), api('agents')]);
      if (closed) return;
      if (missions.status === 'fulfilled') {
        update(missions.value.missions);
        ready(true);
      } else ready(false);
      if (agents.status === 'fulfilled') list(agents.value.agents);
      reconnect(missions.status === 'rejected' || agents.status === 'rejected');
      poll = window.setTimeout(refresh, 2500);
    }
    let statusLoaded = false;
    function check() {
      if (!statusLoaded) {
        api('status').then((d) => {
          if (closed) return;
          statusLoaded = Boolean(d.registryAddress && d.escrowAddress);
          syncNetwork((old) => ({
            ...old,
            registryAddress: d.registryAddress || old.registryAddress,
            escrowAddress: d.escrowAddress || old.escrowAddress,
          }));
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
          syncNetwork((old) => ({
            ...old,
            chainId: Number(d.chainId ?? d.chain_id ?? 43113),
            blockNumber: typeof d.blockNumber === 'number' ? d.blockNumber : null,
            forgeReady: Boolean(d.forgeAvailable ?? d.forge_available),
          }));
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
      setWsState((old) =>
        old === 'disconnected' || old === 'reconnecting' ? 'reconnecting' : 'connecting',
      );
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
  }, [id, attempt]);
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
      ? Math.round((judged.filter((r) => verdict(r) === 'Passed').length * 100) / judged.length) +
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
          <button
            type="button"
            className="proof-trigger"
            aria-haspopup="dialog"
            onClick={() => setProofOpen(true)}
          >
            <ShieldCheck />
            Proof &amp; Contracts
          </button>
          <span role="status" className={health.startsWith('Online') ? 'connection good' : 'connection wait'}>
            <Activity /> {health}
            {health !== waking && (live ? ' · WebSocket live' : ' · Polling')}
          </span>
        </main>
      </div>
      {offline && (
        <div className="reconnect" role="status" aria-live="polite">
          <WifiOff />
          <span>Backend unreachable — retrying every 2.5s</span>
          <button type="button" onClick={() => retry((n) => n + 1)}>
            <RefreshCw />
            Retry now
          </button>
        </div>
      )}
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
        <div className="grid dashboard-grid">
          <div className="launcher-stack">
            <Launcher open={open} />
            <MissionLauncher presets={presets} open={(selection) => open(selection.missionId)} />
          </div>
          <Workbench
            m={m}
            events={events}
            live={live}
            registry={network.registryAddress}
            escrow={network.escrowAddress}
          />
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
                  <td className="tx-cell">
                    {(() => {
                      const real = r.ledger.filter((l) => l.blockNumber != null);
                      const sim = r.ledger.length - real.length;
                      if (!r.ledger.length) return <span className="tx-muted">—</span>;
                      if (!real.length)
                        return (
                          <aside className="tx-sim-pill">
                            {r.ledger.length} step{r.ledger.length === 1 ? '' : 's'} · sim
                          </aside>
                        );
                      return (
                        <div className="tx-cell-list">
                          {real.slice(0, 2).map((l) => (
                            <TxPill
                              key={l.txHash}
                              hash={l.txHash}
                              blockNumber={l.blockNumber}
                              size="sm"
                              variant="success"
                            />
                          ))}
                          {r.ledger.length > 2 && (
                            <aside className="tx-more">
                              +{r.ledger.length - 2} more{sim ? ` · ${sim} sim` : ''}
                            </aside>
                          )}
                        </div>
                      );
                    })()}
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
      <OnChainProofModal
        open={proofOpen}
        onClose={() => setProofOpen(false)}
        mission={m ?? null}
        missionSource={id ? 'selected' : 'latest'}
      />
    </>
  );
}
