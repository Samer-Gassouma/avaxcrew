'use client';

import { useState } from 'react';
import {
  Activity,
  ArrowLeft,
  ArrowUpRight,
  Bot,
  Braces,
  Check,
  CodeXml,
  Copy,
  FileCode,
  KeyRound,
  Layers,
  ListChecks,
  Loader2,
  Play,
  Rocket,
  Server,
  Terminal,
  Users,
  Zap,
} from 'lucide-react';

const DEFAULT_API = 'https://distributors-variation-indirect-melissa.trycloudflare.com';
const API_BASE = (process.env.NEXT_PUBLIC_API_URL || DEFAULT_API).replace(/\/$/, '');
const MCP_URL = `${API_BASE}/mcp`;

const MCP_JSON_SNIPPET = JSON.stringify(
  {
    mcpServers: {
      'mercury-avax': {
        type: 'http',
        url: MCP_URL,
      },
    },
  },
  null,
  2
);

const CURL_TEST_COMMAND = `curl -sS -X POST '${MCP_URL}' \\
  -H 'content-type: application/json' \\
  -H 'accept: application/json, text/event-stream' \\
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"mercury_list_agents","arguments":{}}}'`;

type ToolParam = {
  name: string;
  type: string;
  required?: boolean;
  description: string;
};

type ToolDoc = {
  name: string;
  description: string;
  icon: typeof Users;
  params: ToolParam[];
  returns: string;
  wide?: boolean;
};

const TOOLS: ToolDoc[] = [
  {
    name: 'mercury_list_agents',
    description:
      'List the MERCURY specialist agents available to hire (researcher, developer, verifier) with roles, capabilities, reputation and Snowtrace links.',
    icon: Users,
    params: [],
    returns: 'researcher · developer · verifier',
  },
  {
    name: 'mercury_launch_mission',
    description:
      'Launch a mission. Mode A audits a smart contract target; Mode B runs an autonomous research → develop → verify pipeline. Returns a mission_id immediately; poll mercury_get_mission for progress.',
    icon: Rocket,
    params: [
      {
        name: 'mode',
        type: '"audit" | "mission"',
        description: 'Optional; inferred from target_id (audit) or goal (mission).',
      },
      {
        name: 'target_id',
        type: '"access-control-vault" | "accounting-pool" | "treasury-vault"',
        description: 'Mode A preset audit target.',
      },
      {
        name: 'goal',
        type: 'string',
        description: 'Mode B natural-language mission goal.',
      },
      {
        name: 'budget_avax',
        type: 'string | number',
        description: 'Mission budget in AVAX, e.g. "0.1".',
      },
      {
        name: 'title',
        type: 'string',
        description: 'Optional mission title.',
      },
      {
        name: 'deadline_minutes',
        type: 'integer ≥ 1',
        description: 'Optional deadline in minutes.',
      },
      {
        name: 'max_retries',
        type: 'integer 0–3',
        description: 'Optional retry budget per task.',
      },
    ],
    returns: 'mission_id · status "accepted"',
    wide: true,
  },
  {
    name: 'mercury_get_mission',
    description:
      'Get the current state of a MERCURY mission by id: phase/status, tasks, findings, deliverables, ledger entries and result.',
    icon: FileCode,
    params: [
      {
        name: 'mission_id',
        type: 'string',
        required: true,
        description: 'Mission id returned by mercury_launch_mission, e.g. "m_01".',
      },
    ],
    returns: 'phase · tasks · findings · ledger · result',
  },
  {
    name: 'mercury_get_metrics',
    description:
      'Get aggregate MERCURY protocol metrics: mission counts, active agents, total escrow AVAX, chain id and forge availability.',
    icon: Activity,
    params: [],
    returns: 'total_missions · active_agents · chain_id',
  },
  {
    name: 'mercury_get_contracts',
    description:
      'List the live MERCURY contracts on Avalanche Fuji (43113) with addresses, roles, Snowtrace links and RPC health.',
    icon: Layers,
    params: [],
    returns: '4 contracts · health · chainId 43113',
  },
];

type LiveTest = {
  id: string;
  label: string;
  hint: string;
  payload: Record<string, unknown>;
};

const LIVE_TESTS: LiveTest[] = [
  {
    id: 'initialize',
    label: 'initialize',
    hint: 'MCP handshake',
    payload: {
      jsonrpc: '2.0',
      id: 1,
      method: 'initialize',
      params: {
        protocolVersion: '2024-11-05',
        capabilities: {},
        clientInfo: { name: 'mercury-web', version: '1.0.0' },
      },
    },
  },
  {
    id: 'tools-list',
    label: 'tools/list',
    hint: 'Discover tools',
    payload: {
      jsonrpc: '2.0',
      id: 2,
      method: 'tools/list',
    },
  },
  {
    id: 'list-agents',
    label: 'mercury_list_agents',
    hint: 'tools/call',
    payload: {
      jsonrpc: '2.0',
      id: 3,
      method: 'tools/call',
      params: { name: 'mercury_list_agents', arguments: {} },
    },
  },
  {
    id: 'get-contracts',
    label: 'mercury_get_contracts',
    hint: 'tools/call',
    payload: {
      jsonrpc: '2.0',
      id: 4,
      method: 'tools/call',
      params: { name: 'mercury_get_contracts', arguments: {} },
    },
  },
];

type LiveResult = {
  label: string;
  ok: boolean;
  status: number;
  statusText: string;
  ms: number;
  body: string;
  rpcError?: string;
};

async function copyText(text: string) {
  if (navigator.clipboard?.writeText) {
    await navigator.clipboard.writeText(text);
    return;
  }
  const el = document.createElement('textarea');
  el.value = text;
  el.style.position = 'fixed';
  el.style.opacity = '0';
  document.body.appendChild(el);
  el.select();
  document.execCommand('copy');
  document.body.removeChild(el);
}

function CopyButton({
  text,
  label = 'Copy',
  className = '',
}: {
  text: string;
  label?: string;
  className?: string;
}) {
  const [copied, setCopied] = useState(false);
  async function onCopy() {
    try {
      await copyText(text);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    } catch {
      setCopied(false);
    }
  }
  return (
    <button
      type="button"
      onClick={onCopy}
      aria-label={copied ? 'Copied' : label}
      className={`inline-flex shrink-0 items-center gap-1.5 rounded-md border px-2.5 py-1.5 text-[11px] font-medium transition-colors ${
        copied
          ? 'border-[#5bf3c6]/40 bg-[#5bf3c6]/10 text-[#5bf3c6]'
          : 'border-white/10 bg-white/[0.04] text-zinc-300 hover:border-white/20 hover:bg-white/[0.08] hover:text-white'
      } ${className}`}
    >
      {copied ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
      {copied ? 'Copied' : label}
    </button>
  );
}

function CodeBlock({
  title,
  icon: Icon,
  code,
  copyLabel = 'Copy',
}: {
  title: string;
  icon: typeof CodeXml;
  code: string;
  copyLabel?: string;
}) {
  return (
    <div className="overflow-hidden rounded-xl border border-white/10 bg-[#0b0b0e]">
      <div className="flex items-center gap-2 border-b border-white/10 bg-white/[0.02] px-4 py-2.5">
        <Icon className="h-3.5 w-3.5 text-[#5bf3c6]" />
        <span className="font-mono text-[11px] font-medium tracking-wide text-zinc-400">{title}</span>
        <CopyButton text={code} label={copyLabel} className="ml-auto" />
      </div>
      <pre className="m-0 overflow-x-auto p-4 font-mono text-[12px] leading-relaxed whitespace-pre text-zinc-200">
        {code}
      </pre>
    </div>
  );
}

export default function McpPage() {
  const [activeTest, setActiveTest] = useState<string | null>(null);
  const [result, setResult] = useState<LiveResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function runTest(test: LiveTest) {
    setActiveTest(test.id);
    setError(null);
    const started = performance.now();
    try {
      const res = await fetch(MCP_URL, {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          accept: 'application/json, text/event-stream',
        },
        body: JSON.stringify(test.payload),
        signal: AbortSignal.timeout(15000),
      });
      const raw = await res.text();
      const contentType = res.headers.get('content-type') || '';
      let text = raw;
      if (contentType.includes('text/event-stream')) {
        const dataLines = raw
          .split(/\r?\n/)
          .filter((line) => line.startsWith('data:'))
          .map((line) => line.slice(5).trim())
          .filter(Boolean);
        if (dataLines.length) text = dataLines[dataLines.length - 1];
      }
      let body = text;
      let rpcError: string | undefined;
      if (text.trim()) {
        try {
          const parsed: unknown = JSON.parse(text);
          body = JSON.stringify(parsed, null, 2);
          if (parsed && typeof parsed === 'object' && 'error' in parsed) {
            const rpcErr = (parsed as { error?: unknown }).error;
            if (rpcErr && typeof rpcErr === 'object') {
              const msg = (rpcErr as { message?: unknown }).message;
              rpcError = typeof msg === 'string' ? msg : 'JSON-RPC error';
            } else {
              rpcError = 'JSON-RPC error';
            }
          }
        } catch {
          body = raw;
        }
      }
      setResult({
        label: test.label,
        ok: res.ok && !rpcError,
        status: res.status,
        statusText: res.statusText,
        ms: Math.round(performance.now() - started),
        body: body.trim() ? body : '(empty response body — HTTP 202 Accepted)',
        rpcError,
      });
    } catch (err) {
      setResult(null);
      setError(
        err instanceof Error
          ? err.name === 'TimeoutError'
            ? 'Request timed out after 15s. The MCP endpoint may be waking up — try again.'
            : err.message
          : String(err)
      );
    } finally {
      setActiveTest(null);
    }
  }

  return (
    <main className="mx-auto w-[min(1200px,93%)] pb-16">
      <div className="flex h-[68px] items-center gap-4 border-b border-white/10 text-xs">
        <a
          href="/"
          className="inline-flex items-center gap-1.5 rounded-md px-2 py-1.5 text-zinc-400 transition-colors hover:bg-white/[0.05] hover:text-white"
        >
          <ArrowLeft className="h-3.5 w-3.5" />
          Mission Control
        </a>
        <div className="ml-auto flex items-center gap-2 rounded-full border border-white/10 bg-[#16161b] px-3 py-1.5 text-[11px] text-zinc-400">
          <span className="h-1.5 w-1.5 rounded-full bg-emerald-500" />
          MCP · Streamable HTTP
        </div>
      </div>

      <header className="relative mt-8 overflow-hidden rounded-2xl border border-[#243443]/60 bg-[linear-gradient(110deg,#10232d,#09202b)] p-7 md:p-9">
        <div
          aria-hidden
          className="pointer-events-none absolute inset-0"
          style={{
            background:
              'radial-gradient(circle at 86% 50%, rgba(57,252,202,0.2), transparent 28%), radial-gradient(ellipse at 50% 0%, rgba(91,243,198,0.08), transparent 60%)',
          }}
        />
        <div className="relative">
          <div className="inline-flex items-center gap-1.5 rounded-full border border-[#5bf3c6]/30 bg-[#5bf3c6]/10 px-2.5 py-1 font-mono text-[10px] font-semibold tracking-[0.08em] text-[#5bf3c6] uppercase">
            <Zap className="h-3 w-3" />
            Zero API key · open out of the box
          </div>
          <h1 className="mt-4 mb-2 text-3xl font-semibold tracking-tight text-white md:text-4xl">
            Plug any AI agent into <span className="text-[#e84142]">MERCURY</span>
          </h1>
          <p className="m-0 max-w-2xl text-[13px] leading-relaxed text-[#9bb1c4]">
            Cursor, Grok Build and Claude Code connect directly to the native Streamable HTTP MCP
            endpoint — no install, no headers, no tokens. Discover specialist agents, launch missions
            and follow them to on-chain settlement on Avalanche Fuji.
          </p>

          <div className="mt-5 flex flex-wrap items-center gap-2">
            {['Cursor', 'Grok Build', 'Claude Code'].map((agent) => (
              <span
                key={agent}
                className="inline-flex items-center gap-1.5 rounded-full border border-white/10 bg-white/[0.05] px-2.5 py-1 text-[11px] text-zinc-300"
              >
                <Bot className="h-3.5 w-3.5 text-[#5bf3c6]" />
                {agent}
              </span>
            ))}
          </div>

          <div className="mt-6 flex flex-col gap-2 rounded-xl border border-white/10 bg-[#09090b]/80 p-3 sm:flex-row sm:items-center">
            <div className="flex min-w-0 flex-1 items-center gap-2">
              <Server className="h-4 w-4 shrink-0 text-[#5bf3c6]" />
              <span className="shrink-0 text-[11px] font-medium text-zinc-500">Endpoint</span>
              <code className="min-w-0 overflow-hidden overflow-ellipsis font-mono text-[12px] whitespace-nowrap text-zinc-100">
                {MCP_URL}
              </code>
            </div>
            <CopyButton text={MCP_URL} label="Copy URL" />
          </div>
        </div>
      </header>

      <div className="mt-5 grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
        {[
          { icon: KeyRound, label: 'Auth', value: 'None required' },
          { icon: Zap, label: 'Transport', value: 'Streamable HTTP' },
          { icon: Braces, label: 'Protocol', value: 'MCP 2024-11-05' },
          { icon: ListChecks, label: 'Tools', value: '5 available' },
        ].map((item) => (
          <div
            key={item.label}
            className="flex items-center gap-3 rounded-xl border border-white/10 bg-[#111114] px-4 py-3"
          >
            <div className="grid h-8 w-8 shrink-0 place-items-center rounded-lg border border-white/10 bg-[#16161b] text-[#5bf3c6]">
              <item.icon className="h-4 w-4" />
            </div>
            <div className="min-w-0">
              <div className="text-[10px] font-semibold tracking-[0.07em] text-zinc-500 uppercase">
                {item.label}
              </div>
              <div className="truncate text-[13px] font-medium text-zinc-100">{item.value}</div>
            </div>
          </div>
        ))}
      </div>

      <h2 className="mt-10 mb-4 flex items-center gap-2 text-lg font-semibold tracking-tight text-white">
        <Terminal className="h-4 w-4 text-zinc-500" />
        Connect in 1 click
      </h2>
      <div className="grid gap-4 lg:grid-cols-2">
        <CodeBlock
          title="mcp.json · Cursor / Grok Build / Claude Code"
          icon={CodeXml}
          code={MCP_JSON_SNIPPET}
          copyLabel="Copy mcp.json"
        />
        <CodeBlock
          title="curl · JSON-RPC test command"
          icon={Terminal}
          code={CURL_TEST_COMMAND}
          copyLabel="Copy curl"
        />
      </div>
      <p className="mt-2.5 text-[11px] text-zinc-500">
        Paste the snippet into your agent&apos;s MCP config, or run the curl command to call{' '}
        <code className="font-mono text-zinc-300">mercury_list_agents</code> directly. No headers
        beyond content negotiation — zero API key.
      </p>

      <h2 className="mt-10 mb-4 flex items-center gap-2 text-lg font-semibold tracking-tight text-white">
        <ListChecks className="h-4 w-4 text-zinc-500" />
        5 MCP tools
      </h2>
      <div className="grid gap-4 md:grid-cols-2">
        {TOOLS.map((tool) => (
          <div
            key={tool.name}
            className={`flex flex-col rounded-xl border border-white/10 bg-[#111114] p-5 ${
              tool.wide ? 'md:col-span-2' : ''
            }`}
          >
            <div className="flex items-start gap-3">
              <div className="grid h-9 w-9 shrink-0 place-items-center rounded-lg border border-white/10 bg-[#16161b] text-[#e84142]">
                <tool.icon className="h-[18px] w-[18px]" />
              </div>
              <div className="min-w-0 flex-1">
                <div className="flex flex-wrap items-center gap-2">
                  <code className="font-mono text-[13px] font-semibold text-white">{tool.name}</code>
                  <span className="rounded-full border border-white/10 bg-white/[0.04] px-2 py-0.5 font-mono text-[10px] text-zinc-400">
                    {tool.params.length ? `${tool.params.length} params` : 'no params'}
                  </span>
                </div>
                <p className="mt-1.5 mb-0 text-[12px] leading-relaxed text-zinc-400">
                  {tool.description}
                </p>
              </div>
            </div>

            <div className="mt-4 border-t border-white/10 pt-3">
              {tool.params.length === 0 ? (
                <div className="flex items-center gap-2 font-mono text-[11px] text-zinc-500">
                  <Braces className="h-3.5 w-3.5" />
                  arguments: {'{}'}
                </div>
              ) : (
                <div className={`grid gap-2 ${tool.wide ? 'sm:grid-cols-2' : ''}`}>
                  {tool.params.map((param) => (
                    <div
                      key={param.name}
                      className="rounded-lg border border-white/10 bg-[#0b0b0e] px-3 py-2"
                    >
                      <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                        <code className="font-mono text-[11.5px] font-semibold text-[#5bf3c6]">
                          {param.name}
                        </code>
                        <span className="font-mono text-[10px] text-zinc-500">{param.type}</span>
                        {param.required ? (
                          <span className="rounded-full border border-[#e84142]/40 bg-[#e84142]/10 px-1.5 py-0.5 text-[9px] font-semibold tracking-wide text-[#ff8a8b] uppercase">
                            required
                          </span>
                        ) : (
                          <span className="rounded-full border border-white/10 px-1.5 py-0.5 text-[9px] tracking-wide text-zinc-500 uppercase">
                            optional
                          </span>
                        )}
                      </div>
                      <div className="mt-1 text-[11px] leading-relaxed text-zinc-400">
                        {param.description}
                      </div>
                    </div>
                  ))}
                </div>
              )}
              <div className="mt-2.5 font-mono text-[10.5px] text-zinc-500">
                returns: <span className="text-zinc-400">{tool.returns}</span>
              </div>
            </div>
          </div>
        ))}
      </div>

      <h2 className="mt-10 mb-4 flex items-center gap-2 text-lg font-semibold tracking-tight text-white">
        <Play className="h-4 w-4 text-[#5bf3c6]" />
        Test Live /mcp
      </h2>
      <div className="overflow-hidden rounded-xl border border-white/10 bg-[#111114]">
        <div className="flex flex-col gap-3 border-b border-white/10 p-5 sm:flex-row sm:items-center">
          <div className="min-w-0">
            <div className="flex items-center gap-2 text-[13px] font-medium text-zinc-200">
              <span
                className={`h-2 w-2 rounded-full ${
                  activeTest ? 'animate-pulse bg-amber-400' : 'bg-emerald-500'
                }`}
              />
              Send real JSON-RPC 2.0 requests to {MCP_URL}
            </div>
            <p className="m-0 mt-1 text-[11px] text-zinc-500">
              Responses render as formatted JSON straight from the live endpoint.
            </p>
          </div>
        </div>

        <div className="flex flex-wrap gap-2 border-b border-white/10 bg-[#0b0b0e] p-4">
          {LIVE_TESTS.map((test) => {
            const loading = activeTest === test.id;
            const isCall = test.hint === 'tools/call';
            return (
              <button
                key={test.id}
                type="button"
                onClick={() => runTest(test)}
                disabled={activeTest !== null}
                className={`inline-flex items-center gap-2 rounded-lg border px-3 py-2 font-mono text-[11.5px] font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-50 ${
                  isCall
                    ? 'border-[#e84142]/40 bg-[#e84142]/10 text-[#ff9b9c] hover:border-[#e84142]/70 hover:bg-[#e84142]/20 hover:text-white'
                    : 'border-white/10 bg-white/[0.04] text-zinc-200 hover:border-white/25 hover:bg-white/[0.08] hover:text-white'
                }`}
              >
                {loading ? (
                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                ) : (
                  <Play className="h-3 w-3" />
                )}
                {test.label}
                <span className="font-sans text-[9.5px] font-normal tracking-wide text-zinc-500 uppercase">
                  {test.hint}
                </span>
              </button>
            );
          })}
        </div>

        <div className="p-5">
          {error ? (
            <div
              role="alert"
              className="rounded-lg border border-red-500/30 bg-red-500/10 px-4 py-3 font-mono text-[12px] leading-relaxed text-red-300"
            >
              {error}
            </div>
          ) : !result ? (
            <div className="flex flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-white/10 bg-[#0b0b0e] px-4 py-10 text-center">
              {activeTest ? (
                <>
                  <Loader2 className="h-5 w-5 animate-spin text-[#5bf3c6]" />
                  <span className="text-[12px] text-zinc-400">
                    Calling live /mcp endpoint…
                  </span>
                </>
              ) : (
                <>
                  <Server className="h-5 w-5 text-zinc-600" />
                  <span className="text-[12px] text-zinc-500">
                    Pick a request above to run it live against the MCP server.
                  </span>
                </>
              )}
            </div>
          ) : (
            <div className="overflow-hidden rounded-lg border border-white/10 bg-[#0b0b0e]">
              <div className="flex flex-wrap items-center gap-2 border-b border-white/10 bg-white/[0.02] px-3.5 py-2.5">
                <span className="font-mono text-[11px] font-medium text-zinc-300">
                  {result.label}
                </span>
                <span
                  className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 font-mono text-[10px] ${
                    result.ok
                      ? 'border-emerald-500/30 bg-emerald-500/10 text-emerald-300'
                      : 'border-red-500/30 bg-red-500/10 text-red-300'
                  }`}
                >
                  {result.ok ? <Check className="h-3 w-3" /> : <ArrowUpRight className="h-3 w-3" />}
                  {result.ok ? 'OK' : result.rpcError ? `JSON-RPC error` : 'Error'} · HTTP{' '}
                  {result.status}
                </span>
                <span className="font-mono text-[10px] text-zinc-500">{result.ms} ms</span>
                <CopyButton text={result.body} label="Copy JSON" className="ml-auto" />
              </div>
              {result.rpcError ? (
                <div className="border-b border-red-500/20 bg-red-500/[0.07] px-3.5 py-2 font-mono text-[11px] text-red-300">
                  {result.rpcError}
                </div>
              ) : null}
              <pre className="m-0 max-h-[480px] overflow-auto p-4 font-mono text-[11.5px] leading-relaxed whitespace-pre text-[#c9f7e7]">
                {result.body}
              </pre>
            </div>
          )}
        </div>
      </div>

      <footer className="mt-10 flex flex-wrap items-center justify-between gap-2 border-t border-white/10 pt-5 text-[11px] text-zinc-500">
        <span>
          MERCURY MCP server · <code className="font-mono text-zinc-300">mercury-avax</code> · JSON-RPC
          2.0
        </span>
        <a
          href="/"
          className="inline-flex items-center gap-1 text-zinc-400 transition-colors hover:text-white"
        >
          Back to Mission Control
          <ArrowUpRight className="h-3 w-3" />
        </a>
      </footer>
    </main>
  );
}
