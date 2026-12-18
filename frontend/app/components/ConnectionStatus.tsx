'use client';
import React, { useState, useEffect, useRef, useCallback } from 'react';
import { motion, AnimatePresence } from 'motion/react';
import {
  Wifi,
  WifiOff,
  PlayCircle,
  PauseCircle,
  SkipBack,
  SkipForward,
  Loader2,
  Monitor,
} from 'lucide-react';
import type { MercuryEventType, WalletRole } from '../../../shared/types';

type ConnectionState = 'connecting' | 'connected' | 'disconnected' | 'reconnecting' | 'demo';

interface DemoEvent {
  seq: number;
  type: MercuryEventType;
  timestamp: string;
  actor: WalletRole | 'system';
  message: string;
  missionId: string;
  taskId?: number;
  chain?: {
    txHash: string;
    snowtraceUrl: string;
    blockNumber: number | null;
  };
  data: Record<string, unknown>;
}

const demoEvents: DemoEvent[] = [
  {
    seq: 1,
    type: 'mission.created',
    timestamp: new Date(Date.now() - 300000).toISOString(),
    actor: 'buyer',
    message: 'Mission created: "Invariant Audit: AccessControlVault" · 0.5 AVAX budget',
    missionId: 'demo-mission',
    data: { mode: 'audit', title: 'Invariant Audit: AccessControlVault', budgetAvax: '0.5', onchainMissionId: 1 },
  },
  {
    seq: 2,
    type: 'mission.planned',
    timestamp: new Date(Date.now() - 280000).toISOString(),
    actor: 'buyer',
    message: 'Mission planned: 3 tasks (audit → remediate → verify)',
    missionId: 'demo-mission',
    data: {
      tasks: [
        { title: 'Audit AccessControlVault invariants', kind: 'audit', maxBudgetAvax: '0.15', maxRetries: 2 },
        { title: 'Remediate vulnerabilities', kind: 'remediate', maxBudgetAvax: '0.2', maxRetries: 2 },
        { title: 'Verify patched contract', kind: 'verify', maxBudgetAvax: '0.1', maxRetries: 1 },
      ],
    },
  },
  {
    seq: 3,
    type: 'agent.discovered',
    timestamp: new Date(Date.now() - 260000).toISOString(),
    actor: 'system',
    message: 'Discovered 3 active agents: Auditor, Developer, Verifier',
    missionId: 'demo-mission',
    data: { agents: [] },
  },
  {
    seq: 4,
    type: 'task.created',
    timestamp: new Date(Date.now() - 240000).toISOString(),
    actor: 'buyer',
    message: 'Task #1 created: Audit AccessControlVault invariants (verifier: 0x375D...)',
    missionId: 'demo-mission',
    data: { taskId: 1, title: 'Audit AccessControlVault invariants', kind: 'audit', verifier: '0x375D...', maxBudgetAvax: '0.15', maxRetries: 2 },
  },
  {
    seq: 5,
    type: 'proposal.submitted',
    timestamp: new Date(Date.now() - 220000).toISOString(),
    actor: 'researcher',
    message: 'Auditor / Researcher submitted proposal: 0.12 AVAX',
    missionId: 'demo-mission',
    data: { proposalId: 1, taskId: 1, agent: '0x593E...', agentName: 'Auditor / Researcher', priceAvax: '0.12', proposalHash: '0xabc...', summary: 'Foundry invariant test suite for access control' },
  },
  {
    seq: 6,
    type: 'proposal.accepted',
    timestamp: new Date(Date.now() - 200000).toISOString(),
    actor: 'buyer',
    message: 'Proposal accepted: Auditor / Researcher · 0.12 AVAX reserved',
    missionId: 'demo-mission',
    data: { taskId: 1, proposalId: 1, specialist: '0x593E...', priceAvax: '0.12' },
    chain: { txHash: '0x742a...', snowtraceUrl: 'https://testnet.snowtrace.io/tx/0x742a...', blockNumber: 1234567 },
  },
  {
    seq: 7,
    type: 'task.started',
    timestamp: new Date(Date.now() - 180000).toISOString(),
    actor: 'researcher',
    message: 'Auditor started execution (attempt 1)',
    missionId: 'demo-mission',
    data: { taskId: 1, specialist: '0x593E...', attempt: 1 },
  },
  {
    seq: 8,
    type: 'agent.log',
    timestamp: new Date(Date.now() - 175000).toISOString(),
    actor: 'researcher',
    message: 'Analyzing AccessControlVault.sol… Found setTreasury() missing owner check',
    missionId: 'demo-mission',
    data: { taskId: 1, level: 'info', text: 'Analyzing AccessControlVault.sol… Found setTreasury() missing owner check' },
  },
  {
    seq: 9,
    type: 'deliverable.submitted',
    timestamp: new Date(Date.now() - 160000).toISOString(),
    actor: 'researcher',
    message: 'Deliverable submitted: Invariant test suite + findings report',
    missionId: 'demo-mission',
    data: { taskId: 1, kind: 'report', title: 'Invariant Audit Report', content: '...', deliverableHash: '0xdef...', evidenceHash: '0x123...', attempt: 1 },
  },
  {
    seq: 10,
    type: 'verification.output',
    timestamp: new Date(Date.now() - 155000).toISOString(),
    actor: 'verifier',
    message: 'forge test -vv --match-contract InvariantTest',
    missionId: 'demo-mission',
    data: { taskId: 1, attempt: 1, chunk: '$ forge test -vv --match-contract InvariantTest\nRunning 1 test...\n[FAIL] invariant_treasury_protection (gas: 84723)\nTraces:\n  [FAIL] invariant_treasury_protection\nTest Result: FAILED\n' },
  },
  {
    seq: 11,
    type: 'verification.completed',
    timestamp: new Date(Date.now() - 150000).toISOString(),
    actor: 'verifier',
    message: 'Verification FAILED: invariant_treasury_protection — treasury can be changed by anyone',
    missionId: 'demo-mission',
    data: {
      taskId: 1,
      passed: false,
      kind: 'forge',
      command: 'forge test -vv --match-contract InvariantTest',
      exitCode: 1,
      output: 'FAIL invariant_treasury_protection',
      checks: [
        { name: 'invariant_treasury_protection', passed: false, detail: 'setTreasury callable by non-owner' },
        { name: 'invariant_sweep_protection', passed: false, detail: 'sweep callable by non-owner' },
      ],
      verificationHash: '0xver...',
      notes: 'Critical access control vulnerability found',
      attempt: 1,
    },
  },
  {
    seq: 12,
    type: 'finding.reported',
    timestamp: new Date(Date.now() - 145000).toISOString(),
    actor: 'verifier',
    message: 'Critical finding reported: Unauthorized treasury modification',
    missionId: 'demo-mission',
    data: {
      id: 'finding-1',
      title: 'Unauthorized treasury modification',
      severity: 'critical',
      description: 'setTreasury() and sweep() lack owner checks, allowing any caller to drain funds',
      invariant: 'onlyOwner can call setTreasury/sweep',
      proven: true,
      remediated: false,
    },
  },
  {
    seq: 13,
    type: 'task.created',
    timestamp: new Date(Date.now() - 140000).toISOString(),
    actor: 'buyer',
    message: 'Task #2 created: Remediate vulnerabilities (verifier: 0x375D...)',
    missionId: 'demo-mission',
    data: { taskId: 2, title: 'Remediate vulnerabilities', kind: 'remediate', verifier: '0x375D...', maxBudgetAvax: '0.2', maxRetries: 2 },
  },
  {
    seq: 14,
    type: 'proposal.submitted',
    timestamp: new Date(Date.now() - 130000).toISOString(),
    actor: 'developer',
    message: 'Developer / Patcher submitted proposal: 0.18 AVAX',
    missionId: 'demo-mission',
    data: { proposalId: 2, taskId: 2, agent: '0xa8bD...', agentName: 'Developer / Patcher', priceAvax: '0.18', proposalHash: '0xghi...', summary: 'Add onlyOwner modifier to setTreasury and sweep' },
  },
  {
    seq: 15,
    type: 'proposal.accepted',
    timestamp: new Date(Date.now() - 120000).toISOString(),
    actor: 'buyer',
    message: 'Proposal accepted: Developer / Patcher · 0.18 AVAX reserved',
    missionId: 'demo-mission',
    data: { taskId: 2, proposalId: 2, specialist: '0xa8bD...', priceAvax: '0.18' },
    chain: { txHash: '0x9b1c...', snowtraceUrl: 'https://testnet.snowtrace.io/tx/0x9b1c...', blockNumber: 1234572 },
  },
  {
    seq: 16,
    type: 'remediation.proposed',
    timestamp: new Date(Date.now() - 110000).toISOString(),
    actor: 'developer',
    message: 'Patch proposed for finding-1: Added onlyOwner to setTreasury/sweep',
    missionId: 'demo-mission',
    data: { findingId: 'finding-1', diff: '+    modifier onlyOwner() {\n+        require(msg.sender == owner);\n+        _;\n+    }\n+    function setTreasury(address) external onlyOwner {...}', patchedSource: '// Patched AccessControlVault.sol...' },
  },
  {
    seq: 17,
    type: 'verification.output',
    timestamp: new Date(Date.now() - 100000).toISOString(),
    actor: 'verifier',
    message: 'forge test -vv --match-contract InvariantTest (patched)',
    missionId: 'demo-mission',
    data: { taskId: 2, attempt: 1, chunk: '$ forge test -vv --match-contract InvariantTest\nRunning 1 test...\n[PASS] invariant_treasury_protection (gas: 91234)\nTest Result: PASSED\n' },
  },
  {
    seq: 18,
    type: 'verification.completed',
    timestamp: new Date(Date.now() - 95000).toISOString(),
    actor: 'verifier',
    message: 'Verification PASSED: All invariants hold on patched contract',
    missionId: 'demo-mission',
    data: {
      taskId: 2,
      passed: true,
      kind: 'forge',
      command: 'forge test -vv --match-contract InvariantTest',
      exitCode: 0,
      output: 'PASS invariant_treasury_protection\nPASS invariant_sweep_protection',
      checks: [
        { name: 'invariant_treasury_protection', passed: true, detail: 'setTreasury now owner-only' },
        { name: 'invariant_sweep_protection', passed: true, detail: 'sweep now owner-only' },
      ],
      verificationHash: '0xver2...',
      notes: 'Patch verified — invariants hold, functional tests pass',
      attempt: 1,
    },
  },
  {
    seq: 19,
    type: 'task.settled',
    timestamp: new Date(Date.now() - 90000).toISOString(),
    actor: 'verifier',
    message: 'Task #1 settled: PASS — 0.12 AVAX paid to Auditor / Researcher',
    missionId: 'demo-mission',
    data: { taskId: 1, specialist: '0x593E...', passed: true, paidAvax: '0.12' },
    chain: { txHash: '0x3f8a...', snowtraceUrl: 'https://testnet.snowtrace.io/tx/0x3f8a...', blockNumber: 1234580 },
  },
  {
    seq: 20,
    type: 'task.settled',
    timestamp: new Date(Date.now() - 85000).toISOString(),
    actor: 'verifier',
    message: 'Task #2 settled: PASS — 0.18 AVAX paid to Developer / Patcher',
    missionId: 'demo-mission',
    data: { taskId: 2, specialist: '0xa8bD...', passed: true, paidAvax: '0.18' },
    chain: { txHash: '0x5e2d...', snowtraceUrl: 'https://testnet.snowtrace.io/tx/0x5e2d...', blockNumber: 1234585 },
  },
  {
    seq: 21,
    type: 'reputation.updated',
    timestamp: new Date(Date.now() - 80000).toISOString(),
    actor: 'system',
    message: 'Reputation updated: Auditor +10 (110), Developer +10 (110)',
    missionId: 'demo-mission',
    data: { agent: '0x593E...', reputationScore: 110, completedJobs: 1, failedJobs: 0 },
  },
  {
    seq: 22,
    type: 'budget.refunded',
    timestamp: new Date(Date.now() - 75000).toISOString(),
    actor: 'buyer',
    message: 'Unused budget refunded: 0.2 AVAX returned to buyer',
    missionId: 'demo-mission',
    data: { onchainMissionId: 1, amountAvax: '0.2' },
    chain: { txHash: '0x8a1b...', snowtraceUrl: 'https://testnet.snowtrace.io/tx/0x8a1b...', blockNumber: 1234590 },
  },
  {
    seq: 23,
    type: 'mission.completed',
    timestamp: new Date(Date.now() - 70000).toISOString(),
    actor: 'system',
    message: 'Mission completed: Spent 0.3 AVAX · Refunded 0.2 AVAX',
    missionId: 'demo-mission',
    data: { summary: 'AccessControlVault audited, patched, and verified', spentAvax: '0.3', refundedAvax: '0.2' },
  },
];

export function ConnectionStatus({
  state,
  onToggleDemo,
  demoPlaying = false,
  demoSpeed = 1,
  onSpeedChange,
}: {
  state: ConnectionState;
  onToggleDemo?: () => void;
  demoPlaying?: boolean;
  demoSpeed?: number;
  onSpeedChange?: (speed: number) => void;
}) {
  const getStateConfig = () => {
    switch (state) {
      case 'connected':
        return { icon: Wifi, label: 'Live', color: '#5bf3c6', bg: 'rgba(91, 243, 198, 0.15)', pulse: true };
      case 'connecting':
      case 'reconnecting':
        return { icon: Loader2, label: state === 'connecting' ? 'Connecting…' : 'Reconnecting…', color: '#fde047', bg: 'rgba(253, 224, 71, 0.15)', pulse: true };
      case 'disconnected':
        return { icon: WifiOff, label: 'Offline', color: '#ff8797', bg: 'rgba(255, 135, 151, 0.15)', pulse: false };
      case 'demo':
        return { icon: Monitor, label: 'Demo Playback', color: '#e879f9', bg: 'rgba(232, 121, 249, 0.15)', pulse: demoPlaying };
      default:
        return { icon: WifiOff, label: 'Offline', color: '#ff8797', bg: 'rgba(255, 135, 151, 0.15)', pulse: false };
    }
  };

  const config = getStateConfig();
  const Icon = config.icon;
  const statusContent = (
    <>
      <AnimatePresence mode="wait">
        {config.pulse && (
          <motion.span
            key="pulse"
            className="relative"
            initial={{ scale: 0 }}
            animate={{ scale: 1 }}
            exit={{ scale: 0 }}
            transition={{ duration: 0.2 }}
          >
            <Icon className="w-4 h-4" />
            <motion.span
              className="absolute -inset-1 rounded-full"
              style={{ border: `2px solid ${config.color}`, opacity: 0.6 }}
              animate={{ scale: [1, 1.5], opacity: [0.6, 0] }}
              transition={{ duration: 1.5, repeat: Infinity }}
            />
          </motion.span>
        )}
        {!config.pulse && <Icon className="w-4 h-4" />}
      </AnimatePresence>
      <span className="text-xs font-medium">{config.label}</span>
    </>
  );
  const statusStyle = {
    background: config.bg,
    borderColor: `${config.color}60`,
    color: config.color,
  };

  return (
    <motion.div
      className="flex items-center gap-3 flex-wrap"
      initial={{ opacity: 0, y: -10 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.3 }}
    >
      {onToggleDemo ? (
        <motion.button
          type="button"
          onClick={onToggleDemo}
          className="flex items-center gap-2 px-3 py-1.5 rounded-xl transition-all border"
          style={statusStyle}
          whileHover={{ scale: 1.02 }}
          whileTap={{ scale: 0.98 }}
          aria-pressed={state === 'demo'}
          aria-label={state === 'demo' ? 'Stop demo playback' : 'Start demo playback'}
        >
          {statusContent}
        </motion.button>
      ) : (
        <motion.div
          role="status"
          aria-label={`WebSocket connection: ${config.label}`}
          className="flex items-center gap-2 px-3 py-1.5 rounded-xl transition-all border"
          style={statusStyle}
        >
          {statusContent}
        </motion.div>
      )}

      {state === 'demo' && onToggleDemo && (
        <motion.div
          className="flex items-center gap-2 px-3 py-1.5 rounded-xl"
          style={{ background: 'rgba(232, 121, 249, 0.1)', border: '1px solid rgba(232, 121, 249, 0.3)' }}
          initial={{ opacity: 0, x: -20 }}
          animate={{ opacity: 1, x: 0 }}
        >
          <motion.button
            onClick={() => onSpeedChange?.(Math.max(0.5, demoSpeed - 0.5))}
            className="p-1 rounded-lg hover:bg-white/10 transition-colors"
            aria-label="Slower"
            disabled={demoSpeed <= 0.5}
          >
            <SkipBack className="w-4 h-4" style={{ color: '#e879f9' }} />
          </motion.button>
          <motion.button
            onClick={() => onToggleDemo()}
            className="p-1.5 rounded-lg transition-colors flex items-center justify-center"
            style={{ background: demoPlaying ? 'rgba(232, 121, 249, 0.2)' : 'transparent' }}
            whileTap={{ scale: 0.9 }}
            aria-label={demoPlaying ? 'Pause demo' : 'Play demo'}
          >
            {demoPlaying ? <PauseCircle className="w-5 h-5" style={{ color: '#e879f9' }} /> : <PlayCircle className="w-5 h-5" style={{ color: '#e879f9' }} />}
          </motion.button>
          <motion.button
            onClick={() => onSpeedChange?.(Math.min(4, demoSpeed + 0.5))}
            className="p-1 rounded-lg hover:bg-white/10 transition-colors"
            aria-label="Faster"
            disabled={demoSpeed >= 4}
          >
            <SkipForward className="w-4 h-4" style={{ color: '#e879f9' }} />
          </motion.button>
          <span className="text-xs font-mono px-2" style={{ color: '#e879f9' }}>
            {demoSpeed.toFixed(1)}×
          </span>
        </motion.div>
      )}

      {(state === 'disconnected' || state === 'demo') && (
        <motion.span
          className="px-2 py-1 rounded-lg text-xs font-mono"
          style={{ background: 'rgba(255, 135, 151, 0.1)', border: '1px solid rgba(255, 135, 151, 0.3)', color: '#ff8797' }}
          initial={{ opacity: 0, scale: 0.9 }}
          animate={{ opacity: 1, scale: 1 }}
        >
          {state === 'demo' ? 'Recorded mission playback' : 'Backend offline — waiting for backend'}
        </motion.span>
      )}
    </motion.div>
  );
}

export function DemoPlaybackProvider({
  children,
  onEvent,
}: {
  children: React.ReactNode;
  onEvent: (event: DemoEvent) => void;
}) {
  const [playing, setPlaying] = useState(false);
  const [currentIndex, setCurrentIndex] = useState(0);
  const [speed, setSpeed] = useState(1);
  const timerRef = useRef<number | null>(null);
  const lastTimestampRef = useRef<number>(Date.now());

  const playNext = useCallback(() => {
    if (currentIndex >= demoEvents.length) {
      setPlaying(false);
      setCurrentIndex(0);
      return;
    }

    const event = demoEvents[currentIndex];
    onEvent(event);
    setCurrentIndex((i) => i + 1);

    const nextEvent = demoEvents[currentIndex + 1];
    if (nextEvent) {
      const delay = (new Date(nextEvent.timestamp).getTime() - new Date(event.timestamp).getTime()) / speed;
      timerRef.current = window.setTimeout(playNext, delay);
    } else {
      timerRef.current = window.setTimeout(() => {
        setPlaying(false);
        setCurrentIndex(0);
      }, 2000 / speed);
    }
  }, [currentIndex, speed, onEvent]);

  const toggle = useCallback(() => {
    if (playing) {
      setPlaying(false);
      if (timerRef.current) clearTimeout(timerRef.current);
    } else {
      setPlaying(true);
      if (currentIndex >= demoEvents.length) setCurrentIndex(0);
      playNext();
    }
  }, [playing, currentIndex, playNext]);

  const changeSpeed = useCallback((newSpeed: number) => {
    setSpeed(newSpeed);
  }, []);

  useEffect(() => {
    return () => {
      if (timerRef.current) clearTimeout(timerRef.current);
    };
  }, []);

  return (
    <DemoContext.Provider value={{ playing, speed, toggle, changeSpeed, currentIndex, totalEvents: demoEvents.length }}>
      {children}
    </DemoContext.Provider>
  );
}

const DemoContext = React.createContext<{
  playing: boolean;
  speed: number;
  toggle: () => void;
  changeSpeed: (speed: number) => void;
  currentIndex: number;
  totalEvents: number;
} | null>(null);

export function useDemoPlayback() {
  const ctx = React.useContext(DemoContext);
  if (!ctx) throw new Error('useDemoPlayback must be used within DemoPlaybackProvider');
  return ctx;
}