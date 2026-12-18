'use client';

import { useCallback, useEffect, useRef, useState } from 'react';
import {
  Activity,
  ArrowUpRight,
  Check,
  Copy,
  Download,
  RefreshCw,
  ShieldCheck,
  X,
} from 'lucide-react';
import type { Mission } from '../../../shared/types';

export const FUJI_CHAIN_ID = 43113 as const;
export const FUJI_CONTRACTS = [
  {
    name: 'MercuryRegistry',
    address: '0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6',
  },
  {
    name: 'MercuryEscrow',
    address: '0xa40Eba23edafa19122d79A25C8b655D82d3AFA33',
  },
  {
    name: 'AccessControlVault',
    address: '0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37',
  },
  {
    name: 'AccountingPool',
    address: '0x6555962A703471eDc170a7b4537F4BCb2907c775',
  },
] as const;

const apiBase = (process.env.NEXT_PUBLIC_API_URL || 'http://localhost:8000').replace(/\/$/, '');
const snowtraceAddress = (address: string) => `https://testnet.snowtrace.io/address/${address}`;

interface HealthTelemetry {
  ok?: boolean;
  chain_id?: number;
  chainId?: number;
  blockNumber?: number | null;
  forgeAvailable?: boolean;
  forge_available?: boolean;
  uptime_secs?: number;
  uptimeSecs?: number;
  rpc_mode?: string;
  contracts_configured?: boolean;
}

interface OnChainProofModalProps {
  open: boolean;
  onClose: () => void;
  /** Selected mission, or the latest mission when none is selected. */
  mission?: Mission | null;
  /** Label clarifying whether the exported mission is selected or latest. */
  missionSource?: 'selected' | 'latest';
}

function formatUptime(seconds?: number) {
  if (seconds == null) return '—';
  const s = Math.max(0, Math.floor(seconds));
  const d = Math.floor(s / 86400);
  const h = Math.floor((s % 86400) / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const parts = [
    d ? `${d}d` : '',
    h ? `${h}h` : '',
    m ? `${m}m` : '',
    `${sec}s`,
  ].filter(Boolean);
  return `${parts.join(' ')} (${s}s)`;
}

function displayBoolean(value?: boolean) {
  if (value == null) return '—';
  return value ? 'true' : 'false';
}

export default function OnChainProofModal({
  open,
  onClose,
  mission,
  missionSource = 'latest',
}: OnChainProofModalProps) {
  const [health, setHealth] = useState<HealthTelemetry | null>(null);
  const [healthError, setHealthError] = useState('');
  const [loading, setLoading] = useState(false);
  const [copied, setCopied] = useState('');
  const copyTimer = useRef<number | undefined>(undefined);
  const closeButton = useRef<HTMLButtonElement | null>(null);

  const loadHealth = useCallback(async () => {
    setLoading(true);
    try {
      const response = await fetch(apiBase + '/health', {
        signal: AbortSignal.timeout(12000),
        cache: 'no-store',
      });
      const data = await response.json();
      if (!response.ok) throw Error(data?.error?.message || response.statusText);
      setHealth(data);
      setHealthError('');
    } catch (error) {
      setHealthError(String(error));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    loadHealth();
    const interval = window.setInterval(loadHealth, 5000);
    return () => window.clearInterval(interval);
  }, [open, loadHealth]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKeyDown);
    const previousOverflow = document.body.style.overflow;
    document.body.style.overflow = 'hidden';
    closeButton.current?.focus();
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      document.body.style.overflow = previousOverflow;
    };
  }, [open, onClose]);

  useEffect(() => () => window.clearTimeout(copyTimer.current), []);

  if (!open) return null;

  async function copyAddress(address: string) {
    try {
      if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(address);
      } else {
        const input = document.createElement('textarea');
        input.value = address;
        input.style.position = 'fixed';
        input.style.opacity = '0';
        document.body.appendChild(input);
        input.select();
        document.execCommand('copy');
        input.remove();
      }
      setCopied(address);
      window.clearTimeout(copyTimer.current);
      copyTimer.current = window.setTimeout(() => setCopied(''), 1800);
    } catch {
      setCopied('');
    }
  }

  const chainId = health?.chain_id ?? health?.chainId ?? FUJI_CHAIN_ID;
  const blockNumber = health?.blockNumber;
  const forgeAvailable = health?.forgeAvailable ?? health?.forge_available;
  const uptimeSecs = health?.uptime_secs ?? health?.uptimeSecs;

  function downloadProofJson() {
    const payload = {
      exportedAt: new Date().toISOString(),
      network: 'Avalanche Fuji',
      chainId: FUJI_CHAIN_ID,
      contracts: FUJI_CONTRACTS.map((contract) => ({
        name: contract.name,
        address: contract.address,
        snowtraceUrl: snowtraceAddress(contract.address),
      })),
      addresses: Object.fromEntries(
        FUJI_CONTRACTS.map((contract) => [contract.name, contract.address]),
      ),
      health: health
        ? {
            chain_id: chainId,
            blockNumber: blockNumber ?? null,
            forgeAvailable: forgeAvailable ?? null,
            uptime_secs: uptimeSecs ?? null,
            raw: health,
          }
        : null,
      mission: mission ?? null,
      missionSource: mission ? missionSource : null,
    };
    const blob = new Blob([JSON.stringify(payload, null, 2)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `mercury-proof-${mission?.id || 'latest'}.json`;
    document.body.appendChild(link);
    link.click();
    link.remove();
    URL.revokeObjectURL(url);
  }

  return (
    <div
      className="proof-modal-backdrop"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        className="proof-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="proof-modal-title"
      >
        <header className="proof-modal-header">
          <h2 id="proof-modal-title">
            <ShieldCheck />
            Proof &amp; Contracts
          </h2>
          <small className={health && !healthError ? 'good' : healthError ? 'bad' : 'wait'}>
            {healthError ? 'Telemetry offline' : health ? `Fuji · ${chainId}` : 'Loading'}
          </small>
          <button
            ref={closeButton}
            type="button"
            className="proof-icon-btn"
            aria-label="Close proof and contracts modal"
            onClick={onClose}
          >
            <X />
          </button>
        </header>

        <div className="proof-modal-body">
          <section className="proof-panel" aria-labelledby="proof-contracts-title">
            <div className="proof-panel-title">
              <h3 id="proof-contracts-title">Live contracts · Avalanche Fuji (43113)</h3>
              <span>Avalanche Fuji · {FUJI_CHAIN_ID}</span>
            </div>
            <div className="proof-contract-list">
              {FUJI_CONTRACTS.map((contract) => (
                <div key={contract.address} className="proof-contract-row">
                  <span className="proof-contract-name">{contract.name}</span>
                  <code>{contract.address}</code>
                  <button
                    type="button"
                    className="proof-icon-btn"
                    aria-label={`Copy ${contract.name} address`}
                    title={copied === contract.address ? 'Copied' : `Copy ${contract.name} address`}
                    onClick={() => copyAddress(contract.address)}
                  >
                    {copied === contract.address ? <Check className="good" /> : <Copy />}
                  </button>
                  <a
                    href={snowtraceAddress(contract.address)}
                    target="_blank"
                    rel="noreferrer"
                    className="proof-snowtrace-link"
                  >
                    Snowtrace <ArrowUpRight />
                  </a>
                </div>
              ))}
            </div>
          </section>

          <section className="proof-panel" aria-labelledby="proof-telemetry-title">
            <div className="proof-panel-title">
              <h3 id="proof-telemetry-title">
                <Activity />
                Live /health telemetry
              </h3>
              <button
                type="button"
                className="proof-refresh-btn"
                onClick={loadHealth}
                disabled={loading}
              >
                <RefreshCw />
                {loading ? 'Refreshing…' : 'Refresh'}
              </button>
            </div>
            {healthError && (
              <p className="proof-telemetry-error" role="alert">
                Unable to load /health: {healthError}
              </p>
            )}
            <div className="proof-telemetry">
              <div>
                <span>chain_id</span>
                <code>{health ? chainId : '—'}</code>
              </div>
              <div>
                <span>blockNumber</span>
                <code>{blockNumber == null ? '—' : blockNumber}</code>
              </div>
              <div>
                <span>forgeAvailable</span>
                <code className={forgeAvailable ? 'good' : 'wait'}>
                  {displayBoolean(forgeAvailable)}
                </code>
              </div>
              <div>
                <span>uptime_secs</span>
                <code>{uptimeSecs == null ? '—' : formatUptime(uptimeSecs)}</code>
              </div>
            </div>
            {health?.rpc_mode && (
              <p className="proof-telemetry-meta">
                RPC mode <code>{health.rpc_mode}</code>
                {health.contracts_configured != null && (
                  <>
                    {' · '}Contracts configured{' '}
                    <code>{displayBoolean(health.contracts_configured)}</code>
                  </>
                )}
              </p>
            )}
          </section>

          <section className="proof-panel proof-export-panel" aria-labelledby="proof-export-title">
            <div>
              <h3 id="proof-export-title">Mission proof export</h3>
              <p>
                {mission ? (
                  <>
                    {missionSource === 'selected' ? 'Selected' : 'Latest'} mission{' '}
                    <code>{mission.id}</code> · {mission.title} · {mission.phase}
                  </>
                ) : (
                  'No mission selected yet — the export will include the Fuji contracts only.'
                )}
              </p>
            </div>
            <button type="button" className="proof-download-btn" onClick={downloadProofJson}>
              <Download />
              Download Proof JSON
            </button>
          </section>
        </div>
      </div>
    </div>
  );
}
