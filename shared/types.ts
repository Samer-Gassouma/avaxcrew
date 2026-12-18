/**
 * Shared types for the AvaxCrew backend and frontend.
 * Import from both sides as a relative path: ../../shared/types
 * Keep this file free of runtime dependencies.
 */

export const FUJI_CHAIN_ID = 43113 as const;
export const SNOWTRACE_TX_BASE = "https://testnet.snowtrace.io/tx/";
export const SNOWTRACE_ADDRESS_BASE = "https://testnet.snowtrace.io/address/";

export type AgentRole = "research" | "auditor" | "strategist";

/** Mirrors AgentEscrow.JobStatus onchain. */
export type JobStatus = "Open" | "Assigned" | "Submitted" | "Completed" | "Refunded";

export type Verdict = "approved" | "rejected";

export interface AgentInfo {
  role: AgentRole;
  name: string;
  /** Human description shown in the dashboard. */
  description: string;
  address: string;
  /** Balance in AVAX, decimal string. */
  balanceAvax: string;
  registered: boolean;
  completedJobs: number;
  totalEarnedAvax: string;
  /** Average verifier score, 0-100. */
  reputation: number;
  snowtraceUrl: string;
}

export interface SystemWallet {
  role: "orchestrator" | "verifier" | "deployer";
  address: string;
  balanceAvax: string;
}

export interface TxRefs {
  createJob?: string;
  assignAgent?: string;
  submitDeliverable?: string;
  verifyAndRelease?: string;
}

export interface JobVerdict {
  score: number;
  verdict: Verdict;
  /** Short explanation written by the verifier agent. */
  reasoning: string;
  /** Address that received the bounty (agent if approved, requester if refunded). */
  paidTo: string;
  amountAvax: string;
}

export interface Job {
  /** Backend job id (uuid). */
  id: string;
  /** Onchain job id from AgentEscrow, set once createJob confirms. */
  onchainJobId?: number;
  prompt: string;
  bountyAvax: string;
  /** Role requested by the user, if any. */
  requestedRole?: AgentRole;
  /** Role chosen by the orchestrator. */
  assignedRole?: AgentRole;
  assignedAgent?: string;
  /** Why the orchestrator picked this agent. */
  selectionReason?: string;
  status: JobStatus;
  /** keccak256 of the prompt. */
  goalHash?: string;
  /** keccak256 of the deliverable text. */
  deliverableHash?: string;
  deliverableURI?: string;
  /** Full deliverable text (markdown). */
  deliverable?: string;
  verdict?: JobVerdict;
  txs: TxRefs;
  createdAt: string;
  updatedAt: string;
  error?: string;
}

export type StepType =
  | "job_received"
  | "orchestrator_planning"
  | "bounty_locking"
  | "bounty_locked"
  | "agent_selected"
  | "agent_assigned"
  | "agent_working"
  | "deliverable_ready"
  | "deliverable_submitted"
  | "verifying"
  | "verified"
  | "settling"
  | "settled"
  | "refunded"
  | "error";

export interface StepEvent {
  jobId: string;
  step: StepType;
  /** Who produced the step. */
  actor: "requester" | "orchestrator" | "research" | "auditor" | "strategist" | "verifier" | "chain";
  message: string;
  status?: JobStatus;
  txHash?: string;
  snowtraceUrl?: string;
  /** Optional structured payload (deliverable preview, score, etc.). */
  data?: Record<string, unknown>;
  timestamp: string;
}

// ------------------------------------------------------------ API payloads

export interface HealthResponse {
  ok: boolean;
  service: "avaxcrew";
  chainId: number;
  contractAddress: string | null;
  uptimeSeconds: number;
}

export interface StatusResponse {
  chainId: number;
  network: "avalanche-fuji";
  rpcUrl: string;
  contractAddress: string | null;
  contractSnowtraceUrl: string | null;
  passScore: number;
  agents: AgentInfo[];
  systemWallets: SystemWallet[];
  llmProvider: "openai" | "gemini" | "none";
}

export interface CreateJobRequest {
  prompt: string;
  /** Decimal AVAX amount as string, e.g. "0.01". */
  bountyAvax: string;
  agentRole?: AgentRole;
}

export interface CreateJobResponse {
  id: string;
  status: JobStatus;
  streamUrl: string;
}

export interface JobsResponse {
  jobs: Job[];
}

export interface ApiError {
  error: string;
}

export interface DemoPreset {
  id: string;
  title: string;
  prompt: string;
  bountyAvax: string;
  agentRole: AgentRole;
}

export const DEMO_PRESETS: DemoPreset[] = [
  {
    id: "research-subnets",
    title: "Research: Avalanche L1 landscape",
    prompt:
      "Research the current Avalanche L1 (subnet) landscape: name five notable L1s, what each is used for, and why builders choose Avalanche. Return a concise markdown brief with sources.",
    bountyAvax: "0.01",
    agentRole: "research",
  },
  {
    id: "audit-contract",
    title: "Audit: escrow contract review",
    prompt:
      "Audit a simple Solidity escrow contract that lets a buyer deposit ETH, release to the seller, or refund the buyer. List vulnerabilities, severity, and concrete fixes with code snippets.",
    bountyAvax: "0.02",
    agentRole: "auditor",
  },
  {
    id: "strategy-gtm",
    title: "Strategy: go-to-market for an agent payments protocol",
    prompt:
      "Design a 90-day go-to-market strategy for a protocol where AI agents hire and pay each other onchain. Include target users, channels, milestones and KPIs.",
    bountyAvax: "0.015",
    agentRole: "strategist",
  },
];
