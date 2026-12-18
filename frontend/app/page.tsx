'use client';
import { useEffect, useState } from 'react';
import { Orbit, Rocket, Activity, Terminal, Files, Layers, History, Users } from 'lucide-react';
import type {
  AgentInfo,
  StatusResponse,
  Mission,
  MissionPreset,
  PresetTarget,
  MercuryEvent,
  VerificationReport,
  Finding,
  Deliverable,
  ProposalInfo,
} from '../../shared/types';

const base = (process.env.NEXT_PUBLIC_API_URL || 'http://localhost:8787').replace(/\/$/, '');
async function api<T>(path: string, body?: object): Promise<T> {
  const r = await fetch(
    base + '/api/' + path,
    body
      ? {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify(body),
        }
      : { cache: 'no-store' },
  );
  const data = await r.json();
  if (!r.ok) throw Error(data.error?.message || r.statusText);
  return data;
}
function link(hash?: string | null, type = 'address') {
  return hash ? (
    <a
      title={hash}
      target="_blank"
      rel="noreferrer"
      href={'https://testnet.snowtrace.io/' + type + '/' + hash}
    >
      {hash.slice(0, 6)}…{hash.slice(-4)} ↗
    </a>
  ) : (
    '—'
  );
}
type Presets = { targets: PresetTarget[]; missions: MissionPreset[] };
type Selection = { missionId: string; wsUrl: string };
function Launcher({ presets, open }: { presets: Presets; open: (s: Selection) => void }) {
  const [audit, mode] = useState(true),
    [title, T] = useState(''),
    [prompt, P] = useState(''),
    [budget, B] = useState('0.5'),
    [target, A] = useState(''),
    [busy, set] = useState(false),
    [error, E] = useState('');
  const id = target || presets.targets[0]?.id;
  return (
    <form
      onSubmit={async (e) => {
        e.preventDefault();
        const f = new FormData(e.currentTarget);
        set(true);
        E('');
        try {
          open(
            await api<Selection>('missions', {
              mode: audit ? 'audit' : 'mission',
              title: title.trim() || undefined,
              prompt: prompt.trim(),
              budgetAvax: budget,
              maxRetries: Number(f.get('retry')),
              ...(audit &&
                (id && id !== 'custom' ? { targetId: id } : { source: f.get('source') })),
            }),
          );
        } catch (err) {
          E(String(err));
        } finally {
          set(false);
        }
      }}
    >
      <h2>
        <Rocket />
        Mission launcher
      </h2>
      <div className="grid grid-cols-2 gap-2">
        {['Contract audit + auto-patch', 'General autonomous mission'].map((m, i) => (
          <button
            key={m}
            type="button"
            aria-pressed={audit === (i === 0)}
            onClick={() => {
              mode(!i);
              T('');
              P('');
            }}
          >
            <small>MODE {i ? 'B' : 'A'}</small>
            {m}
          </button>
        ))}
      </div>
      {presets.missions
        .filter((p) => p.mode === (audit ? 'audit' : 'mission'))
        .map((p) => (
          <button
            type="button"
            key={p.id}
            onClick={() => {
              T(p.title);
              P(p.prompt);
              B(p.budgetAvax);
              A(p.targetId || '');
            }}
          >
            + {p.title}
          </button>
        ))}
      <label>
        Mission title
        <input value={title} placeholder="Optional name" onChange={(e) => T(e.target.value)} />
      </label>
      {audit && (
        <>
          <label>
            Benchmark contract
            <select value={id || 'custom'} onChange={(e) => A(e.target.value)}>
              {presets.targets.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.name}
                </option>
              ))}
              <option value="custom">Custom Solidity</option>
            </select>
          </label>
          {(!id || id === 'custom') && (
            <textarea
              required
              name="source"
              aria-label="Solidity source"
              placeholder="Paste Solidity source…"
            />
          )}
        </>
      )}
      <label>
        Objective
        <textarea
          required
          value={prompt}
          onChange={(e) => P(e.target.value)}
          placeholder={
            audit
              ? 'Describe the invariant to verify and repair…'
              : 'Describe the research, build and acceptance criteria…'
          }
        />
      </label>
      <div className="grid grid-cols-2 gap-3">
        <label>
          Budget · AVAX
          <input
            required
            inputMode="decimal"
            pattern="(?!0+([.]0+)?$)[0-9]+([.][0-9]{1,18})?"
            value={budget}
            onChange={(e) => B(e.target.value)}
          />
        </label>
        <label>
          Max retries
          <input name="retry" required type="number" min="0" defaultValue="2" />
        </label>
      </div>
      <button className="launch" disabled={busy || !prompt.trim()}>
        {busy ? 'Submitting…' : 'Launch mission  ↗'}
      </button>
      <strong>{error}</strong>
    </form>
  );
}
export default function Dashboard() {
  const [status, S] = useState<StatusResponse>(),
    [health, H] = useState(false),
    [agents, G] = useState<AgentInfo[]>([]),
    [history, L] = useState<Mission[]>([]),
    [presets, F] = useState<Presets>({ targets: [], missions: [] }),
    [selection, O] = useState<Selection>();
  const refresh = () =>
    api<{ agents: AgentInfo[] }>('agents')
      .then((r) => G(r.agents))
      .catch(() => {});
  useEffect(() => {
    function poll() {
      api<{ ok: boolean }>('health')
        .then((r) => H(r.ok))
        .catch(() => H(false));
      api<StatusResponse>('status')
        .then(S)
        .catch(() => S(undefined));
      api<Presets>('presets')
        .then(F)
        .catch(() => {});
      api<{ missions: Mission[] }>('missions')
        .then((r) => L(r.missions))
        .catch(() => {});
      refresh();
    }
    poll();
    const timer = setInterval(poll, 8000);
    return () => clearInterval(timer);
  }, []);
  const choose = (m: Mission) => ({
    missionId: m.id,
    wsUrl: '/ws/missions/' + encodeURIComponent(m.id),
  });
  const current = selection || (history[0] && choose(history[0]));
  return (
    <main>
      <header>
        <h1>
          <Orbit /> MERCURY
        </h1>
        <span>▲ Avalanche Fuji · 43113</span>
        <span>Registry {link(status?.registryAddress)}</span>
        <span>Escrow {link(status?.escrowAddress)}</span>
        <b>{status?.escrowBalanceAvax ?? '—'} AVAX</b>
        <small className={health ? '' : 'bad'}>● {health ? 'Online' : 'Disconnected'}</small>
      </header>
      <div className="grid lg:grid-cols-[340px_minmax(0,1fr)] gap-4 items-start">
        <aside>
          <Launcher presets={presets} open={O} />
          <section>
            <h2>
              <History />
              Mission history
            </h2>
            {history.length
              ? history.map((m) => (
                  <button
                    className="w-full"
                    key={m.id}
                    aria-pressed={current?.missionId === m.id}
                    onClick={() => O(choose(m))}
                  >
                    <small>{m.phase}</small>
                    {m.title}
                  </button>
                ))
              : 'No missions loaded'}
          </section>
        </aside>
        <div className="min-w-0">
          <Live key={current?.missionId} selection={current} refresh={refresh} />
        </div>
      </div>
      <section>
        <h2>
          <Users />
          Agent marketplace · Reputation leaderboard
        </h2>
        <div className="grid sm:grid-cols-2 xl:grid-cols-4 gap-3">
          {!agents.length && 'Awaiting registry data'}
          {agents.map((a, i) => (
            <article key={a.address}>
              <small>
                #{i + 1} / {a.role} · {a.active ? 'Active' : 'Inactive'}
              </small>
              <h3>{a.name}</h3>
              {a.capabilities}
              <p>Reputation {a.reputationScore} / 1000</p>
              <progress max="1000" value={a.reputationScore} />
              <p>
                {a.completedJobs} completed · {a.failedJobs} failed
              </p>
              Base {a.basePriceAvax} · Earned {a.totalEarnedAvax} AVAX
              <br />
              Balance {a.balanceAvax} AVAX
              <br />
              {link(a.address)}
            </article>
          ))}
        </div>
      </section>
    </main>
  );
}
function Live({ selection, refresh }: { selection?: Selection; refresh: () => void }) {
  const [mission, M] = useState<Mission>(),
    [events, U] = useState<MercuryEvent[]>([]),
    [state, C] = useState('Connecting');
  const path = selection?.wsUrl,
    id = selection?.missionId;
  useEffect(() => {
    if (!id || !path) return;
    let stopped = false,
      socket: WebSocket,
      timer: number,
      revision = 0;
    const route = 'missions/' + encodeURIComponent(id);
    function sync() {
      const request = ++revision;
      api<Mission>(route)
        .then((m) => {
          if (!stopped && request === revision) M(m);
        })
        .catch(() => {});
    }
    function connect() {
      socket = new WebSocket(base.replace(/^http/, 'ws') + path);
      socket.onclose = () => {
        if (!stopped) {
          C('Reconnecting');
          timer = window.setTimeout(connect, 2000);
        }
      };
      socket.onmessage = ({ data }) => {
        if (stopped) return;
        const msg = JSON.parse(data);
        if (msg.event === 'snapshot') {
          revision++;
          M(msg.data.mission);
          U([...msg.data.events].sort((a, b) => a.seq - b.seq));
          C('Live');
        }
        if (msg.event === 'mercury') {
          const e: MercuryEvent = msg.data;
          U((old) =>
            old.some((x) => x.seq === e.seq) ? old : [...old, e].sort((a, b) => a.seq - b.seq),
          );
          if (e.type === 'reputation.updated') refresh();
          if (e.type !== 'verification.output' && e.type !== 'agent.log') sync();
        }
        if (msg.event === 'done') {
          sync();
          C('Finished');
        }
      };
    }
    sync();
    connect();
    return () => {
      stopped = true;
      clearTimeout(timer);
      socket.close();
    };
  }, [id, path]);
  const tasks = mission?.tasks || [];
  const reports = tasks.flatMap((t) => t.verifications);
  const files = tasks.flatMap((t) => t.deliverables);
  const findings = new Map(mission?.findings.map((f) => [f.id, f]));
  const chunks: string[] = [];
  for (const event of events) {
    const d = event.data;
    if (event.type === 'verification.output') chunks.push(String(d.chunk));
    if (
      event.type === 'verification.completed' &&
      !reports.some((r) => r.verificationHash === d.verificationHash)
    )
      reports.push(d as unknown as VerificationReport);
    if (
      event.type === 'deliverable.submitted' &&
      !files.some((f) => f.deliverableHash === d.deliverableHash)
    )
      files.push(d as unknown as Deliverable);
    if (event.type === 'finding.reported' && !findings.has(String(d.id)))
      findings.set(String(d.id), d as unknown as Finding);
  }
  return (
    <>
      <section className="hero">
        <small>Mission control / {id ? state : 'Standby'}</small>
        <h3>{mission?.title || 'Awaiting mission'}</h3>
        {mission ? (
          <>
            {mission.mode === 'audit'
              ? 'Invariant verification & auto-remediation'
              : 'General autonomous mission'}{' '}
            · {mission.budgetAvax} AVAX · <b>{mission.phase}</b>
            <p>{mission.error || mission.result?.summary}</p>
          </>
        ) : (
          'Launch a mission or select a previous run.'
        )}
      </section>
      <section>
        <h2>
          <Activity />
          Agent activity & bid timeline
        </h2>
        {tasks.map((t) => (
          <article key={t.taskId}>
            <b>{t.status}</b> #{t.taskId} {t.title} · retries {t.retryCount}/{t.maxRetries}
            {t.proposals.map((p) => (
              <p key={p.proposalId}>
                {p.agentName} · {p.priceAvax} AVAX {p.accepted && <b>Accepted</b>} — {p.summary}
              </p>
            ))}
          </article>
        ))}
        <div className="scroll">
          {!events.length && 'Waiting for agent activity…'}
          {events
            .filter((e) => e.type !== 'verification.output')
            .map((e) => {
              const p = e.data as unknown as ProposalInfo;
              return (
                <p key={e.seq}>
                  <time>{new Date(e.timestamp).toLocaleTimeString()}</time> <b>{e.actor}</b>{' '}
                  {e.type} · {e.type === 'agent.log' ? String(e.data.text) : e.message}{' '}
                  {e.type.startsWith('proposal.') && (
                    <b>
                      {p.agentName} {p.priceAvax} AVAX{' '}
                      {e.type === 'proposal.accepted' && '✓ Accepted'}
                    </b>
                  )}{' '}
                  {e.chain && link(e.chain.txHash, 'tx')}
                </p>
              );
            })}
        </div>
      </section>
      <section>
        <h2>
          <Terminal />
          Deterministic verification
        </h2>
        <div className="console scroll">
          <pre>{chunks.join('') || (!reports.length && '$ Waiting for verification… ▋')}</pre>
          {reports.map((r, i) => (
            <div key={i}>
              <small>
                {tasks.find((t) => t.taskId === r.taskId)?.kind === 'remediate'
                  ? 'Patch re-verification'
                  : r.kind}{' '}
                · #{r.taskId} / attempt {r.attempt}
              </small>
              <pre>
                $ {r.command} · exit {r.exitCode ?? '—'}
                {'\n'}
                {r.output}
              </pre>
              {r.checks.map((c, j) => (
                <p key={j} className={c.passed ? '' : 'bad'}>
                  {c.passed ? 'PASS' : 'FAIL'} {c.name} {c.detail}
                </p>
              ))}
              <b className={r.passed ? '' : 'bad'}>
                {r.passed ? 'PASS' : 'FAIL'} {r.notes}
              </b>
              <p>{r.verificationHash}</p>
            </div>
          ))}
        </div>
        {[...findings.values()].map((f) => (
          <article key={f.id}>
            <strong>
              {f.severity} · {f.title}
            </strong>{' '}
            {f.proven && 'Proven on EVM'} {f.remediated && '✓ Remediated'}
            <p>{f.description}</p>
            {f.invariant}
          </article>
        ))}
      </section>
      <section>
        <h2>
          <Files />
          Deliverables
        </h2>
        {!files.length && 'No submitted files'}
        {files.map((f, i) => (
          <details key={i}>
            <summary>
              {f.kind} / {f.title} · attempt {f.attempt}
            </summary>
            <Content kind={f.kind} text={f.content} />
            Deliverable {f.deliverableHash}
            <br />
            Evidence {f.evidenceHash}
          </details>
        ))}
        {events
          .filter((e) => e.type === 'remediation.proposed')
          .map((e) => (
            <details key={e.seq}>
              <summary>Proposed patch · {String(e.data.findingId)}</summary>
              <Content kind="patch" text={String(e.data.diff)} />
              <pre>{String(e.data.patchedSource)}</pre>
            </details>
          ))}
      </section>
      <section>
        <h2>
          <Layers />
          Avalanche Fuji escrow ledger
        </h2>
        <div className="overflow-auto">
          <table>
            <thead>
              <tr>
                <th>Step</th>
                <th>From</th>
                <th>AVAX</th>
                <th>Transaction</th>
              </tr>
            </thead>
            <tbody>
              {mission?.ledger.map((l, i) => (
                <tr key={i}>
                  <td>{l.step}</td>
                  <td>{link(l.from)}</td>
                  <td>{l.valueAvax}</td>
                  <td>{link(l.txHash, 'tx')}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        {mission?.result && (
          <b>
            Spent {mission.result.spentAvax} · Refunded {mission.result.refundedAvax} AVAX
          </b>
        )}
      </section>
    </>
  );
}
function Content({ kind, text }: { kind: string; text: string }) {
  if (kind === 'report')
    return (
      <div>
        {text.split('\n').map((line, i) =>
          /^#+ /.test(line) ? (
            <h3 key={i}>{line.replace(/^#+ /, '')}</h3>
          ) : (
            <p key={i}>
              {line
                .replace(/^[-*] /, '• ')
                .split('**')
                .map((s, j) => (j % 2 ? <b key={j}>{s}</b> : s))}
            </p>
          ),
        )}
      </div>
    );
  if (kind === 'patch')
    return (
      <pre>
        {text.split('\n').map((s, i) => (
          <div
            key={i}
            className={s.startsWith('-') ? 'bad' : s.startsWith('+') ? 'text-emerald-300' : ''}
          >
            {s}
          </div>
        ))}
      </pre>
    );
  return <pre>{text}</pre>;
}
