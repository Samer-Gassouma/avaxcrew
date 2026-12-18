'use client';
import { useEffect, useState, useCallback, useRef } from 'react';
import { motion, AnimatePresence } from 'motion/react';
import {
  Orbit,
  Activity,
  Terminal,
  Files,
  Layers,
  History,
  Users,
  Wifi,
  WifiOff,
  RotateCcw,
  AlertCircle,
  CheckCircle,
  XCircle,
} from 'lucide-react';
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
import { MissionLauncher } from './components/MissionLauncher';
import { WorkflowPipeline, WorkflowPipelineLegend } from './components/WorkflowPipeline';
import { ConnectionStatus, DemoPlaybackProvider, useDemoPlayback } from './components/ConnectionStatus';
import { TxPill, TxPillGroup } from './components/TxPill';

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

type Presets = { targets: PresetTarget[]; missions: MissionPreset[] };
type Selection = { missionId: string; wsUrl: string };

function link(hash?: string | null, type = 'address') {
  return hash ? (
    <a title={hash} target="_blank" rel="noreferrer" href={'https://testnet.snowtrace.io/' + type + '/' + hash}>
      {hash.slice(0, 6)}…{hash.slice(-4)} ↗
    </a>
  ) : (
    '—'
  );
}

function PhaseIndicator({ phase, mode }: { phase: Mission['phase']; mode: Mission['mode'] }) {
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
  const currentIndex = phaseOrder.indexOf(phase);
  const pipelineIndex = Math.min(Math.max(Math.floor((currentIndex / phaseOrder.length) * 5), 0), 4);

  const modeLabels = {
    audit: 'Invariant Verification & Auto-Patch',
    mission: 'Autonomous Startup Launch',
  };

  return (
    <motion.div
      className="hero relative overflow-hidden"
      initial={{ opacity: 0, y: 20 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.4 }}
    >
      <WorkflowPipeline currentStage={pipelineIndex} className="mb-4" />
      <WorkflowPipelineLegend />

      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4 mt-6">
        <div>
          <h3 className="text-2xl font-bold text-white">{mode === 'audit' ? '🔍 ' : '🚀 '}{modeLabels[mode]}</h3>
          <p className="text-sm mt-1" style={{ color: '#9bb1c4' }}>
            Budget: <b>{phase === 'created' || phase === 'planning' ? '—' : '0.5'} AVAX</b> · Phase: <b>{phase}</b>
          </p>
        </div>
        <div className="flex items-center gap-4">
          <div className="flex items-center gap-2 px-3 py-1.5 rounded-xl" style={{ background: 'rgba(20, 32, 48, 0.8)', border: '1px solid rgba(36, 52, 67, 0.8)' }}>
            <span className="text-xs uppercase tracking-wider" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>Budget</span>
            <span className="font-mono text-lg font-bold" style={{ color: '#5bf3c6' }}>{phase === 'completed' || phase === 'refunded' ? '0.3' : '0.5'} AVAX</span>
          </div>
          <motion.div
            className="px-4 py-2 rounded-xl font-semibold text-sm flex items-center gap-2"
            style={{
              background: phase === 'error' ? 'rgba(239, 68, 68, 0.15)' : phase === 'completed' || phase === 'refunded' ? 'rgba(34, 197, 94, 0.15)' : 'rgba(253, 224, 71, 0.15)',
              border: phase === 'error' ? '1px solid rgba(239, 68, 68, 0.4)' : phase === 'completed' || phase === 'refunded' ? '1px solid rgba(34, 197, 94, 0.4)' : '1px solid rgba(253, 224, 71, 0.4)',
              color: phase === 'error' ? '#ef4444' : phase === 'completed' || phase === 'refunded' ? '#22c55e' : '#fde047',
            }}
            animate={{ boxShadow: phase === 'completed' || phase === 'refunded' ? '0 0 20px rgba(34, 197, 94, 0.3)' : 'none' }}
            transition={{ duration: 1, repeat: Infinity, repeatType: 'reverse' }}
          >
            {phase === 'error' && <XCircle className="w-4 h-4" />}
            {phase === 'completed' && <CheckCircle className="w-4 h-4" />}
            {(phase !== 'error' && phase !== 'completed' && phase !== 'refunded') && <RotateCcw className="w-4 h-4 animate-spin" />}
            {phase.charAt(0).toUpperCase() + phase.slice(1)}
          </motion.div>
        </div>
      </div>
    </motion.div>
  );
}

function Live({ selection, refresh }: { selection?: Selection; refresh: () => void }) {
  const [mission, setMission] = useState<Mission>();
  const [events, setEvents] = useState<MercuryEvent[]>([]);
  const [wsState, setWsState] = useState<'connecting' | 'connected' | 'disconnected' | 'reconnecting' | 'demo'>('connecting');
  const [demoEvents, setDemoEvents] = useState<MercuryEvent[]>([]);
  const [isDemoMode, setIsDemoMode] = useState(false);

  const path = selection?.wsUrl;
  const id = selection?.missionId;
  const wsBase = base.replace(/^http/, 'ws');
  const revisionRef = useRef(0);
  const stoppedRef = useRef(false);
  const socketRef = useRef<WebSocket | null>(null);
  const timerRef = useRef<number | null>(null);

  const sync = useCallback(() => {
    if (!id) return;
    const request = ++revisionRef.current;
    const route = 'missions/' + encodeURIComponent(id);
    api<Mission>(route)
      .then((m) => {
        if (!stoppedRef.current && request === revisionRef.current) setMission(m);
      })
      .catch(() => {});
  }, [id]);

  const connect = useCallback(() => {
    if (!id || !path || isDemoMode) return;
    stoppedRef.current = false;
    socketRef.current = new WebSocket(wsBase + path);
    socketRef.current.onclose = () => {
      if (!stoppedRef.current && !isDemoMode) {
        setWsState('reconnecting');
        timerRef.current = window.setTimeout(connect, 2000);
      }
    };
    socketRef.current.onopen = () => {
      if (!stoppedRef.current) setWsState('connected');
    };
    socketRef.current.onmessage = ({ data }) => {
      if (stoppedRef.current) return;
      const msg = JSON.parse(data);
      if (msg.event === 'snapshot') {
        revisionRef.current++;
        setMission(msg.data.mission);
        setEvents([...msg.data.events].sort((a, b) => a.seq - b.seq));
        setWsState('connected');
      }
      if (msg.event === 'mercury') {
        const e: MercuryEvent = msg.data;
        setEvents((old) => (old.some((x) => x.seq === e.seq) ? old : [...old, e].sort((a, b) => a.seq - b.seq)));
        if (e.type === 'reputation.updated') refresh();
        if (e.type !== 'verification.output' && e.type !== 'agent.log') sync();
      }
      if (msg.event === 'done') {
        sync();
        setWsState('connected');
      }
    };
    socketRef.current.onerror = () => {
      if (!stoppedRef.current) setWsState('disconnected');
    };
  }, [id, path, isDemoMode, sync, refresh]);

  const handleDemoEvent = useCallback((event: MercuryEvent) => {
    setDemoEvents((old) => (old.some((x) => x.seq === event.seq) ? old : [...old, event].sort((a, b) => a.seq - b.seq)));
    if (event.type === 'mission.completed') {
      sync();
    }
  }, [sync]);

  useEffect(() => {
    if (!id || !path) {
      setWsState('disconnected');
      return;
    }
    setWsState('connecting');
    setEvents([]);
    setDemoEvents([]);
    sync();
    connect();
    return () => {
      stoppedRef.current = true;
      if (timerRef.current) clearTimeout(timerRef.current);
      if (socketRef.current) socketRef.current.close();
    };
  }, [id, path, sync, connect]);

  const toggleDemo = useCallback(() => {
    setIsDemoMode((prev) => !prev);
    if (!isDemoMode) {
      setWsState('demo');
      setEvents([]);
      setDemoEvents([]);
    } else {
      setWsState('disconnected');
    }
  }, [isDemoMode]);

  const allEvents = isDemoMode ? demoEvents : events;
  const tasks = mission?.tasks || [];
  const reports = tasks.flatMap((t) => t.verifications);
  const files = tasks.flatMap((t) => t.deliverables);
  const findings = new Map(mission?.findings.map((f) => [f.id, f]));
  const chunks: string[] = [];
  for (const event of allEvents) {
    const d = event.data;
    if (event.type === 'verification.output') chunks.push(String(d.chunk));
    if (event.type === 'verification.completed' && !reports.some((r) => r.verificationHash === d.verificationHash))
      reports.push(d as unknown as VerificationReport);
    if (event.type === 'deliverable.submitted' && !files.some((f) => f.deliverableHash === d.deliverableHash))
      files.push(d as unknown as Deliverable);
    if (event.type === 'finding.reported' && !findings.has(String(d.id)))
      findings.set(String(d.id), d as unknown as Finding);
  }

  const getPipelineStage = (phase: Mission['phase']): number => {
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
    return Math.min(Math.max(Math.floor((phaseOrder.indexOf(phase) / phaseOrder.length) * 5), 0), 4);
  };

  return (
    <DemoPlaybackProvider onEvent={handleDemoEvent}>
      <LiveContent
        mission={mission}
        events={allEvents}
        tasks={tasks}
        reports={reports}
        files={files}
        findings={findings}
        chunks={chunks}
        wsState={wsState}
        isDemoMode={isDemoMode}
        toggleDemo={toggleDemo}
        pipelineStage={mission ? getPipelineStage(mission.phase) : 0}
        mode={mission?.mode || 'audit'}
      />
    </DemoPlaybackProvider>
  );
}

function LiveContent({
  mission,
  events,
  tasks,
  reports,
  files,
  findings,
  chunks,
  wsState,
  isDemoMode,
  toggleDemo,
  pipelineStage,
  mode,
}: {
  mission?: Mission;
  events: MercuryEvent[];
  tasks: Mission['tasks'];
  reports: VerificationReport[];
  files: Deliverable[];
  findings: Map<string, Finding>;
  chunks: string[];
  wsState: 'connecting' | 'connected' | 'disconnected' | 'reconnecting' | 'demo';
  isDemoMode: boolean;
  toggleDemo: () => void;
  pipelineStage: number;
  mode: Mission['mode'];
}) {
  const { playing, speed, changeSpeed } = useDemoPlayback();

  return (
    <>
      <section className="mb-6">
        {mission ? (
          <PhaseIndicator phase={mission.phase} mode={mode} />
        ) : (
          <motion.div
            className="hero text-center py-16"
            initial={{ opacity: 0, y: 20 }}
            animate={{ opacity: 1, y: 0 }}
          >
            <div className="w-20 h-20 rounded-2xl mx-auto mb-4 flex items-center justify-center" style={{ background: 'rgba(91, 243, 198, 0.1)', border: '1px solid rgba(91, 243, 198, 0.3)' }}>
              <Orbit className="w-10 h-10" style={{ color: '#5bf3c6' }} />
            </div>
            <h3 className="text-2xl font-bold text-white">Awaiting Mission</h3>
            <p className="text-sm mt-2" style={{ color: '#9bb1c4' }}>Launch a mission or select a previous run from history</p>
          </motion.div>
        )}

        <div className="flex items-center justify-between mt-4">
          <ConnectionStatus
            state={wsState}
            onToggleDemo={toggleDemo}
            demoPlaying={playing}
            demoSpeed={speed}
            onSpeedChange={changeSpeed}
          />
        </div>
      </section>

      <section className="mb-6">
        <h2 className="flex items-center gap-2 mb-4">
          <Activity className="w-5 h-5" />
          Agent Activity & Bid Timeline
        </h2>
        <div className="space-y-3">
          {tasks.length > 0 ? (
            tasks.map((t) => (
              <motion.article
                key={t.taskId}
                className="p-4 rounded-xl"
                style={{ background: '#0e1722', border: '1px solid rgba(36, 52, 67, 0.8)' }}
                initial={{ opacity: 0, y: 20 }}
                animate={{ opacity: 1, y: 0 }}
                transition={{ duration: 0.3, delay: t.taskId * 0.05 }}
              >
                <div className="flex flex-wrap items-center gap-3 mb-3">
                  <motion.span
                    className="px-3 py-1 rounded-full text-xs font-semibold uppercase tracking-wider"
                    initial={{ scale: 0.8 }}
                    animate={{ scale: 1 }}
                    style={{
                      background: t.status === 'Completed' ? 'rgba(34, 197, 94, 0.2)' : t.status === 'Failed' ? 'rgba(239, 68, 68, 0.2)' : 'rgba(253, 224, 71, 0.2)',
                      border: t.status === 'Completed' ? '1px solid rgba(34, 197, 94, 0.4)' : t.status === 'Failed' ? '1px solid rgba(239, 68, 68, 0.4)' : '1px solid rgba(253, 224, 71, 0.4)',
                      color: t.status === 'Completed' ? '#22c55e' : t.status === 'Failed' ? '#ef4444' : '#fde047',
                    }}
                  >
                    {t.status}
                  </motion.span>
                  <span className="font-mono text-sm" style={{ color: '#9bb1c4' }}>#{t.taskId}</span>
                  <h4 className="font-medium text-white">{t.title}</h4>
                  <span className="text-xs" style={{ color: 'rgba(155, 177, 196, 0.6)' }}>
                    Retries {t.retryCount}/{t.maxRetries}
                  </span>
                  {t.kind && (
                    <span className="px-2 py-0.5 rounded text-xs font-mono" style={{ background: 'rgba(255,255,255,0.05)', color: 'rgba(155, 177, 196, 0.7)' }}>
                      {t.kind}
                    </span>
                  )}
                </div>
                {t.proposals.length > 0 && (
                  <div className="space-y-2 pl-4 border-l-2" style={{ borderColor: 'rgba(36, 52, 67, 0.6)' }}>
                    {t.proposals.map((p) => (
                      <motion.div
                        key={p.proposalId}
                        className="flex flex-wrap items-center gap-3 p-3 rounded-lg"
                        style={{ background: p.accepted ? 'rgba(34, 197, 94, 0.1)' : '#070e17', border: p.accepted ? '1px solid rgba(34, 197, 94, 0.3)' : '1px solid rgba(36, 52, 67, 0.6)' }}
                        initial={{ opacity: 0, x: -20 }}
                        animate={{ opacity: 1, x: 0 }}
                      >
                        <span className="font-mono text-sm" style={{ color: '#5bf3c6' }}>{p.agentName}</span>
                        <span className="font-mono font-semibold" style={{ color: p.accepted ? '#22c55e' : '#fde047' }}>{p.priceAvax} AVAX</span>
                        {p.accepted && (
                          <motion.span className="px-2 py-0.5 rounded text-xs font-semibold" style={{ background: 'rgba(34, 197, 94, 0.2)', color: '#22c55e' }} initial={{ scale: 0 }} animate={{ scale: 1 }}>
                            ✓ Accepted
                          </motion.span>
                        )}
                        <span className="text-sm flex-1 min-w-[150px]" style={{ color: '#9bb1c4' }}>{p.summary}</span>
                      </motion.div>
                    ))}
                  </div>
                )}
              </motion.article>
            ))
          ) : (
            <motion.p className="text-center py-8" style={{ color: 'rgba(155, 177, 196, 0.5)' }} initial={{ opacity: 0 }} animate={{ opacity: 1 }}>
              No tasks created yet. Mission is in planning phase.
            </motion.p>
          )}

          <motion.div
            className="scroll max-h-[400px] overflow-auto p-2"
            style={{ background: '#070e17', border: '1px solid rgba(36, 52, 67, 0.8)', borderRadius: '12px' }}
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            transition={{ delay: 0.2 }}
          >
            {events.length === 0 ? (
              <p className="text-center py-8 text-sm" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>Waiting for agent activity…</p>
            ) : (
              events
                .filter((e) => e.type !== 'verification.output')
                .map((e, idx) => {
                  const p = e.data as unknown as ProposalInfo;
                  const hasTx = !!e.chain;
                  return (
                    <motion.p
                      key={e.seq}
                      className="flex flex-wrap items-baseline gap-2 text-sm font-mono py-1"
                      initial={{ opacity: 0, y: 10 }}
                      animate={{ opacity: 1, y: 0 }}
                      transition={{ duration: 0.2, delay: idx * 0.02 }}
                    >
                      <time className="text-xs" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>{new Date(e.timestamp).toLocaleTimeString()}</time>
                      <b style={{ color: e.actor === 'buyer' ? '#5bf3c6' : e.actor === 'verifier' ? '#f87171' : e.actor === 'developer' ? '#7dd3fc' : '#e879f9' }}>{e.actor}</b>
                      <span style={{ color: 'rgba(155, 177, 196, 0.7)' }}>{e.type}</span>
                      <span style={{ color: '#9bb1c4' }}>
                        {e.type === 'agent.log' ? String(e.data.text) : e.message}
                      </span>
                      {e.type.startsWith('proposal.') && (
                        <b style={{ color: '#5bf3c6' }}>
                          {p.agentName} {p.priceAvax} AVAX {e.type === 'proposal.accepted' && '✓'}
                        </b>
                      )}
                      {hasTx && <TxPill hash={e.chain!.txHash} blockNumber={e.chain!.blockNumber} size="sm" />}
                    </motion.p>
                  );
                })
            )}
          </motion.div>
        </div>
      </section>

      <section className="mb-6">
        <h2 className="flex items-center gap-2 mb-4">
          <Terminal className="w-5 h-5" />
          Deterministic Verification (Foundry)
        </h2>
        <motion.div
          className="console scroll max-h-[400px] overflow-auto"
          style={{ background: '#070e17', border: '1px solid rgba(36, 52, 67, 0.8)', borderRadius: '12px', fontFamily: 'monospace', fontSize: '13px' }}
          initial={{ opacity: 0, y: 20 }}
          animate={{ opacity: 1, y: 0 }}
        >
          <pre className="p-4 text-sm" style={{ color: '#5bf3c6' }}>
            {chunks.join('') || (!reports.length && '$ Waiting for verification… ▋')}
          </pre>
          {reports.map((r, i) => (
            <motion.div key={i} className="border-t p-4" style={{ borderColor: 'rgba(36, 52, 67, 0.6)' }} initial={{ opacity: 0, y: 10 }} animate={{ opacity: 1, y: 0 }} transition={{ delay: i * 0.05 }}>
              <div className="flex flex-wrap items-center gap-3 mb-3">
                <span className="px-2 py-1 rounded text-xs font-mono" style={{ background: r.kind === 'forge' ? 'rgba(248, 113, 113, 0.2)' : 'rgba(125, 211, 252, 0.2)', color: r.kind === 'forge' ? '#f87171' : '#7dd3fc', border: `1px solid ${r.kind === 'forge' ? 'rgba(248, 113, 113, 0.4)' : 'rgba(125, 211, 252, 0.4)'}` }}>
                  {r.kind}
                </span>
                <span className="text-xs" style={{ color: 'rgba(155, 177, 196, 0.6)' }}>Task #{r.taskId} / Attempt {r.attempt}</span>
                <motion.span
                  className="px-2 py-1 rounded-full text-xs font-semibold"
                  initial={{ scale: 0.8 }}
                  animate={{ scale: 1 }}
                  style={{
                    background: r.passed ? 'rgba(34, 197, 94, 0.2)' : 'rgba(239, 68, 68, 0.2)',
                    border: r.passed ? '1px solid rgba(34, 197, 94, 0.4)' : '1px solid rgba(239, 68, 68, 0.4)',
                    color: r.passed ? '#22c55e' : '#ef4444',
                  }}
                >
                  {r.passed ? 'PASS' : 'FAIL'}
                </motion.span>
              </div>
              <pre className="text-sm mb-3" style={{ color: 'rgba(155, 177, 196, 0.9)', whiteSpace: 'pre-wrap' }}>
                $ {r.command} · exit {r.exitCode ?? '—'}
                {r.output}
              </pre>
              <div className="space-y-1">
                {r.checks.map((c, j) => (
                  <motion.p
                    key={j}
                    className="flex items-center gap-2 text-sm"
                    initial={{ opacity: 0, x: -10 }}
                    animate={{ opacity: 1, x: 0 }}
                    style={{ color: c.passed ? '#22c55e' : '#ef4444' }}
                  >
                    <span className="w-4 h-4 flex-shrink-0 flex items-center justify-center">
                      {c.passed ? <CheckCircle className="w-3 h-3" /> : <XCircle className="w-3 h-3" />}
                    </span>
                    <span className="font-medium">{c.name}</span>
                    <span style={{ color: 'rgba(155, 177, 196, 0.7)' }}>{c.detail}</span>
                  </motion.p>
                ))}
              </div>
              <p className="mt-3 text-xs font-mono" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>{r.verificationHash}</p>
              <p className="mt-1 text-sm" style={{ color: r.passed ? '#22c55e' : '#ef4444' }}><b>{r.notes}</b></p>
            </motion.div>
          ))}
        </motion.div>

        {[...findings.values()].length > 0 && (
          <motion.div className="space-y-3 mt-6" initial={{ opacity: 0 }} animate={{ opacity: 1 }}>
            <h3 className="text-lg font-semibold text-white flex items-center gap-2">
              <AlertCircle className="w-5 h-5" style={{ color: '#ef4444' }} />
              Findings
            </h3>
            {[...findings.values()].map((f) => (
              <motion.article
                key={f.id}
                className="p-4 rounded-xl"
                style={{
                  background: '#0e1722',
                  border: `1px solid ${f.severity === 'critical' ? 'rgba(239, 68, 68, 0.4)' : f.severity === 'high' ? 'rgba(249, 115, 22, 0.4)' : 'rgba(253, 224, 71, 0.4)'}`,
                }}
                initial={{ opacity: 0, y: 10 }}
                animate={{ opacity: 1, y: 0 }}
              >
                <div className="flex flex-wrap items-center gap-2 mb-2">
                  <span className="px-2 py-1 rounded-full text-xs font-semibold uppercase tracking-wider" style={{
                    background: f.severity === 'critical' ? 'rgba(239, 68, 68, 0.2)' : f.severity === 'high' ? 'rgba(249, 115, 22, 0.2)' : 'rgba(253, 224, 71, 0.2)',
                    border: f.severity === 'critical' ? '1px solid rgba(239, 68, 68, 0.4)' : f.severity === 'high' ? '1px solid rgba(249, 115, 22, 0.4)' : '1px solid rgba(253, 224, 71, 0.4)',
                    color: f.severity === 'critical' ? '#ef4444' : f.severity === 'high' ? '#f97316' : '#fde047',
                  }}>
                    {f.severity}
                  </span>
                  <h4 className="font-semibold text-white">{f.title}</h4>
                  {f.proven && <span className="px-2 py-0.5 rounded text-xs font-mono" style={{ background: 'rgba(34, 197, 94, 0.2)', color: '#22c55e', border: '1px solid rgba(34, 197, 94, 0.4)' }}>Proven on EVM</span>}
                  {f.remediated && <span className="px-2 py-0.5 rounded text-xs font-mono" style={{ background: 'rgba(91, 243, 198, 0.2)', color: '#5bf3c6', border: '1px solid rgba(91, 243, 198, 0.4)' }}>✓ Remediated</span>}
                </div>
                <p className="text-sm mb-2" style={{ color: '#9bb1c4' }}>{f.description}</p>
                <p className="text-xs font-mono" style={{ color: 'rgba(155, 177, 196, 0.6)', background: '#070e17', padding: '8px', borderRadius: '6px' }}>{f.invariant}</p>
              </motion.article>
            ))}
          </motion.div>
        )}
      </section>

      <section className="mb-6">
        <h2 className="flex items-center gap-2 mb-4">
          <Files className="w-5 h-5" />
          Deliverables
        </h2>
        <motion.div className="space-y-3" initial={{ opacity: 0 }} animate={{ opacity: 1 }}>
          {files.length === 0 && (
            <p className="text-center py-8 text-sm" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>No submitted files yet</p>
          )}
          {files.map((f, i) => (
            <motion.details key={i} className="rounded-xl" style={{ background: '#0e1722', border: '1px solid rgba(36, 52, 67, 0.8)' }} initial={{ opacity: 0, y: 10 }} animate={{ opacity: 1, y: 0 }} transition={{ delay: i * 0.05 }}>
              <summary className="flex items-center gap-3 p-4 cursor-pointer list-none">
                <span className="px-2 py-1 rounded text-xs font-mono" style={{ background: 'rgba(255,255,255,0.05)', color: 'rgba(155, 177, 196, 0.7)' }}>{f.kind}</span>
                <span className="font-medium text-white">{f.title}</span>
                <span className="text-xs" style={{ color: 'rgba(155, 177, 196, 0.6)' }}>Attempt {f.attempt}</span>
              </summary>
              <div className="px-4 pb-4">
                <Content kind={f.kind} text={f.content} />
                <div className="flex flex-wrap gap-4 mt-4 text-xs" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>
                  <span>Deliverable: <code>{f.deliverableHash}</code></span>
                  <span>Evidence: <code>{f.evidenceHash}</code></span>
                </div>
              </div>
            </motion.details>
          ))}
        </motion.div>
      </section>

      <section className="mb-6">
        <h2 className="flex items-center gap-2 mb-4">
          <Layers className="w-5 h-5" />
          Avalanche Fuji Escrow Ledger
        </h2>
        <motion.div
          className="overflow-auto rounded-xl"
          style={{ background: '#0e1722', border: '1px solid rgba(36, 52, 67, 0.8)' }}
          initial={{ opacity: 0, y: 20 }}
          animate={{ opacity: 1, y: 0 }}
        >
          <table className="w-full">
            <thead>
              <tr className="border-b" style={{ borderColor: 'rgba(36, 52, 67, 0.8)' }}>
                <th className="text-left p-3 text-xs uppercase tracking-wider" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>Step</th>
                <th className="text-left p-3 text-xs uppercase tracking-wider" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>From</th>
                <th className="text-left p-3 text-xs uppercase tracking-wider" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>To</th>
                <th className="text-left p-3 text-xs uppercase tracking-wider" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>AVAX</th>
                <th className="text-left p-3 text-xs uppercase tracking-wider" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>Transaction</th>
                <th className="text-left p-3 text-xs uppercase tracking-wider" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>Block</th>
              </tr>
            </thead>
            <tbody>
              {mission?.ledger.map((l, i) => (
                <motion.tr key={i} className="border-b" style={{ borderColor: 'rgba(36, 52, 67, 0.4)' }} initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ delay: i * 0.03 }}>
                  <td className="p-3 font-mono text-sm" style={{ color: '#5bf3c6' }}>{l.step}</td>
                  <td className="p-3"><TxPill hash={l.from} label="From" size="sm" variant="default" /></td>
                  <td className="p-3">{l.to ? <TxPill hash={l.to} label="To" size="sm" variant="default" /> : <span style={{ color: 'rgba(155, 177, 196, 0.4)' }}>—</span>}</td>
                  <td className="p-3 font-mono text-sm font-semibold" style={{ color: '#5bf3c6' }}>{l.valueAvax}</td>
                  <td className="p-3"><TxPill hash={l.txHash} blockNumber={l.blockNumber} size="sm" variant="success" /></td>
                  <td className="p-3 text-xs font-mono" style={{ color: 'rgba(155, 177, 196, 0.6)' }}>{l.blockNumber ? `#${l.blockNumber.toLocaleString()}` : '—'}</td>
                </motion.tr>
              ))}
            </tbody>
          </table>
          {mission?.result && (
            <motion.div className="p-4 border-t flex flex-wrap items-center gap-4" style={{ borderColor: 'rgba(36, 52, 67, 0.6)' }} initial={{ opacity: 0, y: 10 }} animate={{ opacity: 1, y: 0 }}>
              <div className="flex items-center gap-2 px-3 py-1.5 rounded-lg" style={{ background: 'rgba(239, 68, 68, 0.15)', border: '1px solid rgba(239, 68, 68, 0.3)', color: '#ef4444' }}>
                <span className="text-xs uppercase tracking-wider">Spent</span>
                <span className="font-mono font-bold">{mission.result.spentAvax} AVAX</span>
              </div>
              <div className="flex items-center gap-2 px-3 py-1.5 rounded-lg" style={{ background: 'rgba(34, 197, 94, 0.15)', border: '1px solid rgba(34, 197, 94, 0.3)', color: '#22c55e' }}>
                <span className="text-xs uppercase tracking-wider">Refunded</span>
                <span className="font-mono font-bold">{mission.result.refundedAvax} AVAX</span>
              </div>
              <div className="flex items-center gap-2 px-3 py-1.5 rounded-lg" style={{ background: 'rgba(91, 243, 198, 0.15)', border: '1px solid rgba(91, 243, 198, 0.3)', color: '#5bf3c6' }}>
                <span className="text-xs uppercase tracking-wider">Net</span>
                <span className="font-mono font-bold">{(parseFloat(mission.result.spentAvax) - parseFloat(mission.result.refundedAvax)).toFixed(4)} AVAX</span>
              </div>
            </motion.div>
          )}
        </motion.div>
      </section>
    </>
  );
}

function Content({ kind, text }: { kind: string; text: string }) {
  if (kind === 'report')
    return (
      <div className="prose prose-invert max-w-none text-sm" style={{ color: '#9bb1c4' }}>
        {text.split('\n').map((line, i) =>
          /^#+ /.test(line) ? (
            <h3 key={i} className="text-lg font-bold text-white mt-4 mb-2">{line.replace(/^#+ /, '')}</h3>
          ) : (
            <p key={i} className="my-1">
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
      <pre className="text-sm overflow-auto p-3 rounded" style={{ background: '#070e17', border: '1px solid rgba(36, 52, 67, 0.6)', color: '#9bb1c4' }}>
        {text.split('\n').map((s, i) => (
          <div key={i} className={s.startsWith('-') ? 'text-red-400' : s.startsWith('+') ? 'text-emerald-300' : ''}>
            {s}
          </div>
        ))}
      </pre>
    );
  return <pre className="text-sm overflow-auto p-3 rounded" style={{ background: '#070e17', border: '1px solid rgba(36, 52, 67, 0.6)', color: '#9bb1c4' }}>{text}</pre>;
}

export default function Dashboard() {
  const [status, setStatus] = useState<StatusResponse>();
  const [health, setHealth] = useState(false);
  const [agents, setAgents] = useState<AgentInfo[]>([]);
  const [history, setHistory] = useState<Mission[]>([]);
  const [presets, setPresets] = useState<Presets>({ targets: [], missions: [] });
  const [selection, setSelection] = useState<Selection>();

  const refresh = useCallback(() =>
    api<{ agents: AgentInfo[] }>('agents')
      .then((r) => setAgents(r.agents))
      .catch(() => {}),
  []);

  useEffect(() => {
    function poll() {
      api<{ ok: boolean }>('health')
        .then((r) => setHealth(r.ok))
        .catch(() => setHealth(false));
      api<StatusResponse>('status')
        .then(setStatus)
        .catch(() => setStatus(undefined));
      api<Presets>('presets')
        .then(setPresets)
        .catch(() => {});
      api<{ missions: Mission[] }>('missions')
        .then((r) => setHistory(r.missions))
        .catch(() => {});
      refresh();
    }
    poll();
    const timer = setInterval(poll, 8000);
    return () => clearInterval(timer);
  }, [refresh]);

  const choose = (m: Mission) => ({
    missionId: m.id,
    wsUrl: '/ws/missions/' + encodeURIComponent(m.id),
  });
  const current = selection || (history[0] && choose(history[0]));

  return (
    <main className="min-h-screen">
      <header className="sticky top-0 z-50 backdrop-blur-lg border-b">
        <div className="max-w-7xl mx-auto px-4 py-4">
          <div className="flex flex-wrap items-center gap-4">
            <motion.h1 className="flex items-center gap-3 font-bold" initial={{ opacity: 0, x: -20 }} animate={{ opacity: 1, x: 0 }} style={{ fontSize: '19px', letterSpacing: '5px', color: '#edf8ff' }}>
              <Orbit className="w-8 h-8" style={{ color: '#5bf3c6' }} />
              MERCURY
            </motion.h1>

            <motion.div className="flex flex-wrap items-center gap-3 ml-auto" initial={{ opacity: 0, x: 20 }} animate={{ opacity: 1, x: 0 }} transition={{ delay: 0.1 }}>
              <div className="px-3 py-1.5 rounded-xl text-xs font-mono" style={{ background: 'rgba(20, 32, 48, 0.8)', border: '1px solid rgba(36, 52, 67, 0.8)', color: '#9bb1c4' }}>
                ▲ Avalanche Fuji · 43113
              </div>
              <div className="flex items-center gap-2 px-3 py-1.5 rounded-xl" style={{ background: 'rgba(20, 32, 48, 0.8)', border: '1px solid rgba(36, 52, 67, 0.8)' }}>
                <span className="text-xs uppercase tracking-wider" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>Registry</span>
                {link(status?.registryAddress || null, 'address')}
              </div>
              <div className="flex items-center gap-2 px-3 py-1.5 rounded-xl" style={{ background: 'rgba(20, 32, 48, 0.8)', border: '1px solid rgba(36, 52, 67, 0.8)' }}>
                <span className="text-xs uppercase tracking-wider" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>Escrow</span>
                {link(status?.escrowAddress || null, 'address')}
              </div>
              <div className="flex items-center gap-2 px-3 py-1.5 rounded-xl" style={{ background: 'rgba(91, 243, 198, 0.15)', border: '1px solid rgba(91, 243, 198, 0.3)', color: '#5bf3c6' }}>
                <span className="text-xs uppercase tracking-wider">Balance</span>
                <b className="font-mono">{status?.escrowBalanceAvax ?? '—'} AVAX</b>
              </div>
              <div className="flex items-center gap-2 px-3 py-1.5 rounded-xl" style={{ background: health ? 'rgba(34, 197, 94, 0.15)' : 'rgba(239, 68, 68, 0.15)', border: health ? '1px solid rgba(34, 197, 94, 0.3)' : '1px solid rgba(239, 68, 68, 0.3)', color: health ? '#22c55e' : '#ef4444' }}>
                <motion.span className="w-2 h-2 rounded-full" animate={{ scale: health ? [1, 1.2, 1] : 1 }} transition={{ duration: 1.5, repeat: health ? Infinity : 0 }} style={{ background: health ? '#22c55e' : '#ef4444' }} />
                <span className="text-xs font-medium">{health ? 'Online' : 'Disconnected'}</span>
              </div>
            </motion.div>
          </div>
        </div>
      </header>

      <div className="max-w-7xl mx-auto px-4 py-6">
        <div className="grid lg:grid-cols-[340px_minmax(0,1fr)] gap-6 items-start">
          <aside className="lg:sticky lg:top-24 space-y-6">
            <motion.div initial={{ opacity: 0, y: 20 }} animate={{ opacity: 1, y: 0 }}>
              <MissionLauncher presets={presets} open={setSelection} />
            </motion.div>

            <motion.section initial={{ opacity: 0, y: 20 }} animate={{ opacity: 1, y: 0 }} transition={{ delay: 0.1 }}>
              <h2 className="flex items-center gap-2 mb-4">
                <History className="w-5 h-5" />
                Mission History
              </h2>
              {history.length ? (
                <div className="space-y-2">
                  {history.map((m) => (
                    <motion.button
                      key={m.id}
                      className="w-full p-3 rounded-xl text-left transition-all border"
                      onClick={() => setSelection(choose(m))}
                      style={{
                        background: current?.missionId === m.id ? 'rgba(91, 243, 198, 0.1)' : '#0e1722',
                        borderColor: current?.missionId === m.id ? 'rgba(91, 243, 198, 0.4)' : 'rgba(36, 52, 67, 0.8)',
                        color: current?.missionId === m.id ? '#5bf3c6' : '#edf8ff',
                      }}
                      whileHover={{ y: -1, boxShadow: '0 4px 16px rgba(0,0,0,0.3)' }}
                      whileTap={{ scale: 0.99 }}
                      aria-pressed={current?.missionId === m.id}
                      initial={{ opacity: 0, x: -20 }}
                      animate={{ opacity: 1, x: 0 }}
                      transition={{ delay: history.indexOf(m) * 0.03 }}
                    >
                      <div className="flex items-center justify-between">
                        <span className="text-xs uppercase tracking-wider font-medium" style={{ color: m.phase === 'error' ? '#ef4444' : m.phase === 'completed' || m.phase === 'refunded' ? '#22c55e' : '#fde047' }}>
                          {m.phase}
                        </span>
                        <span className="text-xs font-mono" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>{m.mode === 'audit' ? 'AUDIT' : 'MSN'}</span>
                      </div>
                      <p className="font-medium mt-1 truncate">{m.title || 'Untitled Mission'}</p>
                      <p className="text-xs mt-1" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>
                        {m.budgetAvax} AVAX · {new Date(m.createdAt).toLocaleString()}
                      </p>
                    </motion.button>
                  ))}
                </div>
              ) : (
                <p className="text-center py-8 text-sm" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>No missions loaded</p>
              )}
            </motion.section>
          </aside>

          <div className="min-w-0">
            <Live key={current?.missionId} selection={current} refresh={refresh} />
          </div>
        </div>

        <motion.section className="mt-12" initial={{ opacity: 0, y: 20 }} animate={{ opacity: 1, y: 0 }}>
          <h2 className="flex items-center gap-2 mb-6">
            <Users className="w-6 h-6" />
            Agent Marketplace · Reputation Leaderboard
          </h2>
          <div className="grid sm:grid-cols-2 xl:grid-cols-4 gap-4">
            {agents.length === 0 ? (
              <motion.div className="col-span-full text-center py-12" style={{ color: 'rgba(155, 177, 196, 0.5)' }} initial={{ opacity: 0 }} animate={{ opacity: 1 }}>
                <div className="w-16 h-16 rounded-2xl mx-auto mb-4 flex items-center justify-center" style={{ background: 'rgba(20, 32, 48, 0.8)', border: '1px solid rgba(36, 52, 67, 0.8)' }}>
                  <Users className="w-8 h-8" />
                </div>
                <p>Awaiting registry data from backend</p>
              </motion.div>
            ) : (
              agents.map((a, i) => (
                <motion.article
                  key={a.address}
                  className="p-4 rounded-xl transition-all"
                  style={{ background: '#0e1722', border: a.active ? '1px solid rgba(91, 243, 198, 0.3)' : '1px solid rgba(36, 52, 67, 0.8)' }}
                  whileHover={{ y: -4, boxShadow: '0 12px 32px rgba(0,0,0,0.4)', borderColor: a.active ? 'rgba(91, 243, 198, 0.6)' : 'rgba(36, 52, 67, 0.6)' }}
                  initial={{ opacity: 0, y: 20 }}
                  animate={{ opacity: 1, y: 0 }}
                  transition={{ delay: i * 0.05 }}
                >
                  <div className="flex items-center justify-between mb-3">
                    <span className="text-xs uppercase tracking-wider font-medium" style={{ color: a.active ? '#5bf3c6' : 'rgba(155, 177, 196, 0.5)' }}>
                      #{i + 1} · {a.role}
                    </span>
                    <span className="px-2 py-0.5 rounded-full text-xs" style={{ background: a.active ? 'rgba(34, 197, 94, 0.2)' : 'rgba(239, 68, 68, 0.2)', color: a.active ? '#22c55e' : '#ef4444', border: a.active ? '1px solid rgba(34, 197, 94, 0.4)' : '1px solid rgba(239, 68, 68, 0.4)' }}>
                      {a.active ? 'Active' : 'Inactive'}
                    </span>
                  </div>
                  <h3 className="text-lg font-bold text-white mb-1">{a.name}</h3>
                  <p className="text-sm mb-3" style={{ color: '#9bb1c4' }}>{a.capabilities}</p>
                  <div className="space-y-2">
                    <div>
                      <div className="flex justify-between text-xs mb-1" style={{ color: 'rgba(155, 177, 196, 0.6)' }}>
                        <span>Reputation</span>
                        <span className="font-mono font-semibold" style={{ color: '#5bf3c6' }}>{a.reputationScore} / 1000</span>
                      </div>
                      <progress max="1000" value={a.reputationScore} className="w-full h-2 rounded" style={{ accentColor: '#5bf3c6' }} />
                    </div>
                    <div className="flex justify-between text-sm" style={{ color: '#9bb1c4' }}>
                      <span>{a.completedJobs} completed · {a.failedJobs} failed</span>
                    </div>
                    <div className="flex justify-between text-sm" style={{ color: '#9bb1c4' }}>
                      <span>Base {a.basePriceAvax} AVAX</span>
                      <span>Earned {a.totalEarnedAvax} AVAX</span>
                    </div>
                    <div className="flex justify-between text-sm" style={{ color: '#9bb1c4' }}>
                      <span>Balance {a.balanceAvax} AVAX</span>
                    </div>
                    <div className="pt-2 border-t" style={{ borderColor: 'rgba(36, 52, 67, 0.6)' }}>
                      <TxPill hash={a.address} label="" size="sm" variant="default" />
                    </div>
                  </div>
                </motion.article>
              ))
            )}
          </div>
        </motion.section>
      </div>
    </main>
  );
}