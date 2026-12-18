/**
 * Shared types for the MERCURY backend and frontend.
 * Import from both sides as a relative path: ../../shared/types
 * Keep this file free of runtime dependencies.
 * The canonical description of the API and event schema is CONTEXT.md.
 */

export const FUJI_CHAIN_ID = 43113 as const;
export const FUJI_RPC_URL = "https://api.avax-test.network/ext/bc/C/rpc";
export const SNOWTRACE_TX_BASE = "https://testnet.snowtrace.io/tx/";
export const SNOWTRACE_ADDRESS_BASE = "https://testnet.snowtrace.io/address/";

/** audit = Smart-Contract Invariant Verification & Auto-Remediation; mission = general Research -> Build -> Verify. */
export type MissionMode = "audit" | "mission";

export type AgentRole = "buyer" | "researcher" | "developer" | "verifier";

export type WalletRole = "buyer" | "researcher" | "developer" | "verifier";

/** Mirrors MercuryEscrow.TaskStatus onchain (index = enum value). */
export type TaskStatus = "None" | "Open" | "Assigned" | "Submitted" | "Completed" | "Failed" | "Cancelled";

/** Backend-side lifecycle of a mission, finer than the onchain state. */
export type MissionPhase =
  | "created"
  | "planning"
  | "bidding"
  | "executing"
  | "verifying"
  | "remediating"
  | "settling"
  | "completed"
  | "refunded"
  | "error";

export type Severity = "critical" | "high" | "medium" | "low" | "info";

export interface AgentInfo {
  address: string;
  name: string;
  role: string;
  capabilities: string;
  /** Decimal AVAX string. */
  basePriceAvax: string;
  endpoint: string;
  stakeAvax: string;
  completedJobs: number;
  failedJobs: number;
  /** 0..1000, starts at 100. */
  reputationScore: number;
  totalEarnedAvax: string;
  active: boolean;
  /** Wallet balance, decimal AVAX string. */
  balanceAvax: string;
  snowtraceUrl: string;
}

export interface ProposalInfo {
  proposalId: number;
  taskId: number;
  agent: string;
  agentName: string;
  priceAvax: string;
  proposalHash: string;
  summary: string;
  accepted: boolean;
}

export interface CheckResult {
  name: string;
  passed: boolean;
  detail: string;
}

export interface VerificationReport {
  taskId: number;
  passed: boolean;
  /** "forge" for deterministic Foundry runs, "checks" for general acceptance checks. */
  kind: "forge" | "checks";
  command: string;
  exitCode: number | null;
  output: string;
  checks: CheckResult[];
  verificationHash: string;
  notes: string;
  attempt: number;
}

export interface Deliverable {
  taskId: number;
  kind: "report" | "source" | "patch" | "test" | "artifact";
  title: string;
  /** Markdown or source code. */
  content: string;
  language?: string;
  deliverableHash: string;
  evidenceHash: string;
  attempt: number;
}

export interface Finding {
  id: string;
  title: string;
  severity: Severity;
  description: string;
  invariant: string;
  proven: boolean;
  remediated: boolean;
}

export interface TaskInfo {
  taskId: number;
  missionId: number;
  title: string;
  kind: "research" | "audit" | "develop" | "remediate" | "verify";
  status: TaskStatus;
  verifier: string;
  specialist: string | null;
  priceAvax: string | null;
  maxBudgetAvax: string;
  maxRetries: number;
  retryCount: number;
  proposals: ProposalInfo[];
  deliverables: Deliverable[];
  verifications: VerificationReport[];
}

export interface LedgerEntry {
  step: MercuryEventType;
  txHash: string;
  snowtraceUrl: string;
  blockNumber: number | null;
  from: string;
  to: string | null;
  valueAvax: string;
  timestamp: string;
}

export interface Mission {
  id: string;
  onchainMissionId: number | null;
  mode: MissionMode;
  title: string;
  prompt: string;
  budgetAvax: string;
  phase: MissionPhase;
  targetId: string | null;
  tasks: TaskInfo[];
  findings: Finding[];
  ledger: LedgerEntry[];
  result: { summary: string; spentAvax: string; refundedAvax: string } | null;
  error: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface CreateMissionRequest {
  mode: MissionMode;
  title?: string;
  prompt: string;
  budgetAvax: string;
  /** audit mode: preset target id ("access-control-vault" | "accounting-pool") or omit when source is given. */
  targetId?: string;
  /** audit mode: custom Solidity source. */
  source?: string;
  maxRetries?: number;
  deadlineMinutes?: number;
}

export interface StatusResponse {
  ok: boolean;
  chainId: number;
  network: "avalanche-fuji";
  rpcUrl: string;
  registryAddress: string | null;
  escrowAddress: string | null;
  escrowBalanceAvax: string;
  contractsDeployed: boolean;
  forgeAvailable: boolean;
  llmProvider: string;
  agents: AgentInfo[];
}

export interface PresetTarget {
  id: string;
  name: string;
  contractName: string;
  file: string;
  knownIssue: string;
  invariant: string;
  source: string;
}

export interface MissionPreset {
  id: string;
  mode: MissionMode;
  title: string;
  prompt: string;
  budgetAvax: string;
  targetId?: string;
}

/** WebSocket event types streamed on /ws/missions/{id}. */
export type MercuryEventType =
  | "mission.created"
  | "mission.planned"
  | "agent.discovered"
  | "task.created"
  | "proposal.submitted"
  | "proposal.accepted"
  | "task.started"
  | "agent.log"
  | "deliverable.submitted"
  | "verification.output"
  | "verification.completed"
  | "finding.reported"
  | "remediation.proposed"
  | "task.retry"
  | "task.settled"
  | "reputation.updated"
  | "budget.refunded"
  | "mission.completed"
  | "mission.error";

export interface ChainRef {
  txHash: string;
  snowtraceUrl: string;
  blockNumber: number | null;
}

export interface MercuryEvent<T = Record<string, unknown>> {
  seq: number;
  missionId: string;
  type: MercuryEventType;
  timestamp: string;
  actor: WalletRole | "system";
  message: string;
  taskId?: number;
  chain?: ChainRef;
  data: T;
}

export interface WsServerMessage {
  event: "snapshot" | "mercury" | "done";
  data: unknown;
}
