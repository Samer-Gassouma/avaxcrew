'use client';
import { motion } from 'motion/react';
import { ExternalLink, Copy, Check, Loader2 } from 'lucide-react';
import { useState, useCallback } from 'react';

interface TxPillProps {
  hash: string;
  blockNumber?: number | null;
  label?: string;
  size?: 'sm' | 'md' | 'lg';
  variant?: 'default' | 'success' | 'pending' | 'failed';
  onClick?: () => void;
}

const variantStyles = {
  default: { bg: 'rgba(36, 52, 67, 0.8)', border: 'rgba(91, 243, 198, 0.3)', text: '#5bf3c6', iconColor: '#5bf3c6' },
  success: { bg: 'rgba(34, 197, 94, 0.15)', border: 'rgba(34, 197, 94, 0.4)', text: '#22c55e', iconColor: '#22c55e' },
  pending: { bg: 'rgba(253, 224, 71, 0.15)', border: 'rgba(253, 224, 71, 0.4)', text: '#fde047', iconColor: '#fde047' },
  failed: { bg: 'rgba(239, 68, 68, 0.15)', border: 'rgba(239, 68, 68, 0.4)', text: '#ef4444', iconColor: '#ef4444' },
};

const sizeStyles = {
  sm: { px: '8px', py: '4px', gap: '6px', fontSize: '11px', iconSize: '12px', hashLen: 6 },
  md: { px: '12px', py: '6px', gap: '8px', fontSize: '12px', iconSize: '14px', hashLen: 8 },
  lg: { px: '16px', py: '8px', gap: '10px', fontSize: '13px', iconSize: '16px', hashLen: 10 },
};

export function TxPill({
  hash,
  blockNumber,
  label,
  size = 'md',
  variant = 'default',
  onClick,
}: TxPillProps) {
  const [copied, setCopied] = useState(false);
  const [loading, setLoading] = useState(false);

  const styles = variantStyles[variant];
  const sizes = sizeStyles[size];

  const shortHash = `${hash.slice(0, sizes.hashLen)}…${hash.slice(-4)}`;
  const snowtraceUrl = `https://testnet.snowtrace.io/tx/${hash}`;

  const handleCopy = async (e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setLoading(true);
    try {
      await navigator.clipboard.writeText(hash);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch {
      setCopied(false);
    } finally {
      setLoading(false);
    }
  };

  const handleClick = (e: React.MouseEvent) => {
    if (onClick) {
      onClick();
    } else {
      window.open(snowtraceUrl, '_blank', 'noopener,noreferrer');
    }
  };

  return (
    <motion.div
      className="tx-pill relative flex items-center gap-2 group"
      style={{
        background: styles.bg,
        border: `1px solid ${styles.border}`,
        borderRadius: '10px',
        padding: `${sizes.py} ${sizes.px}`,
        color: styles.text,
        fontSize: sizes.fontSize,
        fontFamily: 'monospace',
        fontWeight: 500,
        transition: 'all 0.2s ease',
        whiteSpace: 'nowrap',
      }}
      whileHover={{
        background: `${styles.border}40`,
        boxShadow: `0 4px 16px ${styles.iconColor}30`,
        transform: 'translateY(-1px)',
      }}
      whileTap={{ scale: 0.97 }}
      title={hash}
    >
      <button
        type="button"
        onClick={handleClick}
        className="flex items-center gap-2"
        style={{
          background: 'none',
          border: 0,
          padding: 0,
          margin: 0,
          color: 'inherit',
          font: 'inherit',
          cursor: 'pointer',
        }}
        aria-label={`View transaction ${shortHash} on Snowtrace`}
      >
        <span style={{ opacity: 0.7 }}>{label || 'Tx'}</span>
        <span className="flex items-center gap-1" style={{ fontSize: sizes.fontSize }}>
          {shortHash}
        </span>
      </button>

      <motion.div
        className="absolute inset-0 rounded-[10px] opacity-0 group-hover:opacity-100 pointer-events-none"
        style={{ background: `linear-gradient(90deg, transparent, ${styles.iconColor}10, transparent)` }}
        transition={{ duration: 0.3 }}
      />

      <div className="flex items-center gap-1 ml-1">
        <motion.button
          type="button"
          onClick={handleCopy}
          disabled={loading || copied}
          className="p-1 rounded transition-colors"
          style={{ color: styles.iconColor, opacity: 0.6, background: 'none', border: 0, margin: 0 }}
          whileHover={{ opacity: 1, scale: 1.1 }}
          whileTap={{ scale: 0.9 }}
          aria-label={copied ? 'Copied!' : 'Copy hash'}
          title={copied ? 'Copied!' : 'Copy hash'}
        >
          {loading ? (
            <Loader2 className="animate-spin" style={{ width: sizes.iconSize, height: sizes.iconSize }} />
          ) : copied ? (
            <Check style={{ width: sizes.iconSize, height: sizes.iconSize }} />
          ) : (
            <Copy style={{ width: sizes.iconSize, height: sizes.iconSize }} />
          )}
        </motion.button>

        <motion.a
          href={snowtraceUrl}
          target="_blank"
          rel="noopener noreferrer"
          className="p-1 rounded transition-colors"
          style={{ color: styles.iconColor, opacity: 0.6 }}
          whileHover={{ opacity: 1, scale: 1.1 }}
          whileTap={{ scale: 0.9 }}
          aria-label="Open on Snowtrace"
          title="Open on Snowtrace"
        >
          <ExternalLink style={{ width: sizes.iconSize, height: sizes.iconSize }} />
        </motion.a>
      </div>

      {blockNumber != null && (
        <motion.span
          className="ml-1 px-1.5 py-0.5 rounded text-[10px] font-mono"
          style={{ background: 'rgba(255,255,255,0.05)', color: 'rgba(155, 177, 196, 0.7)' }}
          initial={{ opacity: 0, scale: 0.8 }}
          animate={{ opacity: 1, scale: 1 }}
        >
          #{blockNumber.toLocaleString()}
        </motion.span>
      )}
    </motion.div>
  );
}

export function TxPillGroup({ hashes, maxVisible = 3, ...props }: { hashes: Array<{ hash: string; blockNumber?: number | null; label?: string }>; maxVisible?: number } & Omit<TxPillProps, 'hash' | 'blockNumber' | 'label'>) {
  const visible = hashes.slice(0, maxVisible);
  const remaining = hashes.length - maxVisible;

  return (
    <div className="flex flex-wrap items-center gap-2">
      {visible.map((tx, i) => (
        <TxPill key={tx.hash} hash={tx.hash} blockNumber={tx.blockNumber} label={tx.label} {...props} />
      ))}
      {remaining > 0 && (
        <motion.button
          className="px-3 py-1.5 rounded-lg text-xs font-mono transition-colors"
          style={{ background: 'rgba(20, 32, 48, 0.8)', border: '1px solid rgba(36, 52, 67, 0.8)', color: '#9bb1c4' }}
          whileHover={{ background: 'rgba(36, 52, 67, 0.8)', color: '#5bf3c6', borderColor: 'rgba(91, 243, 198, 0.5)' }}
          whileTap={{ scale: 0.97 }}
        >
          +{remaining} more
        </motion.button>
      )}
    </div>
  );
}