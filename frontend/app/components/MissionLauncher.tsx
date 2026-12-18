'use client';
import { useState, useRef, useEffect } from 'react';
import { motion, AnimatePresence } from 'motion/react';
import { Zap, FlaskConical, Rocket, Play, Settings, ArrowRight, Check, X, Loader2 } from 'lucide-react';
import type { PresetTarget, MissionPreset } from '../../../shared/types';
type Presets = { targets: PresetTarget[]; missions: MissionPreset[] };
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

interface Selection {
  missionId: string;
  wsUrl: string;
}

interface MissionLauncherProps {
  presets: Presets;
  open: (s: Selection) => void;
}

export function MissionLauncher({ presets, open }: MissionLauncherProps) {
  const [mode, setMode] = useState<'audit' | 'mission'>('audit');
  const [title, setTitle] = useState('');
  const [prompt, setPrompt] = useState('');
  const [budget, setBudget] = useState('0.5');
  const [targetId, setTargetId] = useState('');
  const [customSource, setCustomSource] = useState('');
  const [maxRetries, setMaxRetries] = useState(2);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [selectedPreset, setSelectedPreset] = useState<string | null>(null);
  const formRef = useRef<HTMLFormElement>(null);

  const auditPresets = presets.missions.filter((p) => p.mode === 'audit');
  const missionPresets = presets.missions.filter((p) => p.mode === 'mission');
  const currentPresets = mode === 'audit' ? auditPresets : missionPresets;

  const handleModeChange = (newMode: 'audit' | 'mission') => {
    setMode(newMode);
    setTitle('');
    setPrompt('');
    setSelectedPreset(null);
    setTargetId('');
    setCustomSource('');
  };

  const handlePresetClick = (preset: MissionPreset) => {
    setTitle(preset.title);
    setPrompt(preset.prompt);
    setBudget(preset.budgetAvax);
    setSelectedPreset(preset.id);
    if (mode === 'audit' && preset.targetId) {
      setTargetId(preset.targetId);
      setCustomSource('');
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!prompt.trim()) return;

    setBusy(true);
    setError('');

    try {
      const formData = new FormData(formRef.current!);
      const selection = await api<Selection>('missions', {
        mode,
        title: title.trim() || undefined,
        prompt: prompt.trim(),
        budgetAvax: budget,
        maxRetries,
        ...(mode === 'audit' &&
          (targetId && targetId !== 'custom' ? { targetId } : { source: customSource })),
      });
      open(selection);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const modeConfigs: Record<'audit' | 'mission', {
    label: string;
    shortLabel: string;
    icon: React.ComponentType<{ className?: string }>;
    color: string;
    bgColor: string;
    borderColor: string;
    description: string;
  }> = {
    audit: {
      label: 'Smart-Contract Invariant Audit & Auto-Patch',
      shortLabel: 'Invariant Audit & Auto-Patch',
      icon: FlaskConical,
      color: '#f87171',
      bgColor: 'rgba(248, 113, 113, 0.15)',
      borderColor: 'rgba(248, 113, 113, 0.4)',
      description: 'Analyze Solidity contracts, write Foundry invariant tests, auto-patch vulnerabilities',
    },
    mission: {
      label: 'Autonomous Startup Launch',
      shortLabel: 'Autonomous Startup Launch',
      icon: Rocket,
      color: '#5bf3c6',
      bgColor: 'rgba(91, 243, 198, 0.15)',
      borderColor: 'rgba(91, 243, 198, 0.4)',
      description: 'Research → Build → Verify full startup pipeline with agent marketplace',
    },
  };

  const currentConfig = modeConfigs[mode];

  return (
    <motion.form
      ref={formRef}
      onSubmit={handleSubmit}
      className="space-y-4"
      initial={{ opacity: 0, y: 20 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.4 }}
    >
      <div className="flex items-center gap-3 mb-2">
        <motion.div
          className="w-10 h-10 rounded-xl flex items-center justify-center"
          style={{ background: currentConfig.bgColor, border: `1px solid ${currentConfig.borderColor}` }}
          whileHover={{ scale: 1.05, rotate: 3 }}
          transition={{ duration: 0.2 }}
        >
          <span style={{ color: currentConfig.color, display: 'inline-block' }}>
            <currentConfig.icon className="w-5 h-5" />
          </span>
        </motion.div>
        <div>
          <h2 className="text-lg font-bold text-white" style={{ color: currentConfig.color }}>
            {currentConfig.shortLabel}
          </h2>
          <p className="text-xs" style={{ color: 'rgba(155, 177, 196, 0.7)' }}>
            {currentConfig.description}
          </p>
        </div>
      </div>

      <motion.div
        className="grid grid-cols-2 gap-2"
        initial={{ opacity: 0, y: 10 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ duration: 0.3, delay: 0.1 }}
      >
        {(['audit', 'mission'] as const).map((m) => {
          const config = modeConfigs[m];
          return (
            <motion.button
              key={m}
              type="button"
              onClick={() => handleModeChange(m as 'audit' | 'mission')}
              className="relative p-3 rounded-xl text-left transition-all border-2"
              style={{
                background: mode === m ? config.bgColor : 'rgba(20, 32, 48, 0.8)',
                borderColor: mode === m ? config.borderColor : 'rgba(36, 52, 67, 0.8)',
                color: mode === m ? config.color : '#9bb1c4',
              }}
              whileHover={{ y: -2, boxShadow: `0 8px 24px ${config.color}20` }}
              whileTap={{ scale: 0.98 }}
              aria-pressed={mode === m}
            >
              <div className="flex items-center gap-2">
                <span style={{ color: config.color, display: 'inline-block' }}>
                  <config.icon className="w-4 h-4 flex-shrink-0" />
                </span>
                <span className="font-medium text-sm">{m === 'audit' ? 'MODE A' : 'MODE B'}</span>
              </div>
              <div className="text-xs mt-1 opacity-80">{config.shortLabel}</div>
              {mode === m && (
                <motion.div
                  className="absolute -top-1 -right-1 w-5 h-5 rounded-full flex items-center justify-center"
                  style={{ background: config.color }}
                  initial={{ scale: 0 }}
                  animate={{ scale: 1 }}
                >
                  <Check className="w-3 h-3" style={{ color: '#061721' }} />
                </motion.div>
              )}
            </motion.button>
          );
        })}
      </motion.div>

      <AnimatePresence mode="wait">
        {currentPresets.length > 0 && (
          <motion.div
            initial={{ opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: 'auto' }}
            exit={{ opacity: 0, height: 0 }}
            transition={{ duration: 0.3 }}
            className="space-y-2"
          >
            <p className="text-xs uppercase tracking-wider" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>
              Quick start presets
            </p>
            <div className="flex flex-wrap gap-2">
              {currentPresets.map((p) => (
                <motion.button
                  key={p.id}
                  type="button"
                  onClick={() => handlePresetClick(p)}
                  className="px-3 py-2 rounded-lg text-sm font-medium transition-all border"
                  style={{
                    background: selectedPreset === p.id ? currentConfig.bgColor : 'rgba(20, 32, 48, 0.8)',
                    borderColor: selectedPreset === p.id ? currentConfig.borderColor : 'rgba(36, 52, 67, 0.8)',
                    color: selectedPreset === p.id ? currentConfig.color : '#9bb1c4',
                  }}
                  whileHover={{ y: -1 }}
                  whileTap={{ scale: 0.97 }}
                  aria-pressed={selectedPreset === p.id}
                >
                  <span className="flex items-center gap-1">
                    <Play className="w-3 h-3" />
                    {p.title}
                  </span>
                </motion.button>
              ))}
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      <motion.div
        className="space-y-3"
        initial={{ opacity: 0, y: 10 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ duration: 0.3, delay: 0.15 }}
      >
        <label className="block">
          <span className="block text-xs uppercase tracking-wider mb-1" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>
            Mission title
          </span>
          <input
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            placeholder="Optional name for this mission"
            className="w-full px-3 py-2 rounded-lg border bg-[#070e17] text-white placeholder:text-gray-500 focus:outline-none transition-all"
            style={{ borderColor: 'rgba(36, 52, 67, 0.8)' }}
          />
        </label>

        {mode === 'audit' && (
          <AnimatePresence mode="wait">
            <motion.div
              initial={{ opacity: 0, y: -10 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -10 }}
              transition={{ duration: 0.2 }}
              className="space-y-3"
            >
              <label className="block">
                <span className="block text-xs uppercase tracking-wider mb-1" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>
                  Benchmark contract
                </span>
                <select
                  value={targetId || 'custom'}
                  onChange={(e) => {
                    setTargetId(e.target.value);
                    if (e.target.value !== 'custom') setCustomSource('');
                  }}
                  className="w-full px-3 py-2 rounded-lg border bg-[#070e17] text-white focus:outline-none transition-all"
                  style={{ borderColor: 'rgba(36, 52, 67, 0.8)' }}
                >
                  {presets.targets.map((t) => (
                    <option key={t.id} value={t.id}>
                      {t.name}
                    </option>
                  ))}
                  <option value="custom">Custom Solidity source…</option>
                </select>
              </label>
              {(!targetId || targetId === 'custom') && (
                <motion.textarea
                  initial={{ opacity: 0, height: 0 }}
                  animate={{ opacity: 1, height: 'auto' }}
                  exit={{ opacity: 0, height: 0 }}
                  value={customSource}
                  onChange={(e) => setCustomSource(e.target.value)}
                  placeholder="Paste Solidity contract source code…"
                  className="w-full px-3 py-2 rounded-lg border bg-[#070e17] text-white placeholder:text-gray-500 focus:outline-none transition-all font-mono text-sm min-h-[120px] resize-y"
                  style={{ borderColor: 'rgba(36, 52, 67, 0.8)' }}
                  rows={6}
                />
              )}
            </motion.div>
          </AnimatePresence>
        )}

        <label className="block">
          <span className="block text-xs uppercase tracking-wider mb-1" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>
            Objective
          </span>
          <textarea
            required
            value={prompt}
            onChange={(e) => setPrompt(e.target.value)}
            placeholder={
              mode === 'audit'
                ? 'Describe the invariant to verify and repair (e.g., "Owner-only treasury changes, no unauthorized fund sweeps")…'
                : 'Describe the research, build and acceptance criteria (e.g., "Research 3 competitors for AI landing page, build responsive page, verify accessibility")…'
            }
            className="w-full px-3 py-2 rounded-lg border bg-[#070e17] text-white placeholder:text-gray-500 focus:outline-none transition-all min-h-[80px] resize-y"
            style={{ borderColor: 'rgba(36, 52, 67, 0.8)' }}
            rows={4}
          />
        </label>

        <div className="grid grid-cols-2 gap-3">
          <label className="block">
            <span className="block text-xs uppercase tracking-wider mb-1" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>
              Budget · AVAX
            </span>
            <input
              required
              inputMode="decimal"
              pattern="(?!0+([.]0+)?$)[0-9]+([.][0-9]{1,18})?"
              value={budget}
              onChange={(e) => setBudget(e.target.value)}
              className="w-full px-3 py-2 rounded-lg border bg-[#070e17] text-white focus:outline-none transition-all"
              style={{ borderColor: 'rgba(36, 52, 67, 0.8)' }}
            />
          </label>
          <label className="block">
            <span className="block text-xs uppercase tracking-wider mb-1" style={{ color: 'rgba(155, 177, 196, 0.5)' }}>
              Max retries
            </span>
            <input
              type="number"
              min="0"
              max="5"
              value={maxRetries}
              onChange={(e) => setMaxRetries(Number(e.target.value))}
              className="w-full px-3 py-2 rounded-lg border bg-[#070e17] text-white focus:outline-none transition-all"
              style={{ borderColor: 'rgba(36, 52, 67, 0.8)' }}
            />
          </label>
        </div>

        {error && (
          <motion.p
            initial={{ opacity: 0, y: -10 }}
            animate={{ opacity: 1, y: 0 }}
            className="text-sm"
            style={{ color: '#ff8797' }}
          >
            {error}
          </motion.p>
        )}

        <motion.button
          type="submit"
          disabled={busy || !prompt.trim()}
          className="w-full py-3 rounded-xl font-bold text-lg transition-all relative overflow-hidden"
          style={{
            background: busy || !prompt.trim()
              ? 'rgba(91, 243, 198, 0.3)'
              : 'linear-gradient(135deg, #5bf3c6, #3de8b8)',
            color: busy || !prompt.trim() ? 'rgba(6, 23, 33, 0.6)' : '#061721',
            border: 'none',
          }}
          whileHover={{ y: -2, boxShadow: '0 12px 32px rgba(91, 243, 198, 0.3)' }}
          whileTap={{ scale: 0.98 }}
          aria-busy={busy}
        >
          <span className="relative flex items-center justify-center gap-2">
            {busy ? (
              <>
                <Loader2 className="w-5 h-5 animate-spin" />
                Submitting mission…
              </>
            ) : (
              <>
                Launch mission
                <ArrowRight className="w-5 h-5" />
              </>
            )}
          </span>
        </motion.button>
      </motion.div>
    </motion.form>
  );
}