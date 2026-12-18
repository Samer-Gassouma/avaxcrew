'use client';
import { useState, useEffect, useRef } from 'react';
import { motion, animate } from 'motion/react';

interface PipelineStage {
  id: string;
  label: string;
  description: string;
  icon: React.ReactNode;
  color: string;
  bgColor: string;
}

const stages: PipelineStage[] = [
  {
    id: 'buyer',
    label: 'Buyer',
    description: 'Creates mission, escrows budget',
    icon: (
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
        <path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2" />
        <circle cx="12" cy="7" r="4" />
      </svg>
    ),
    color: '#5bf3c6',
    bgColor: 'rgba(91, 243, 198, 0.15)',
  },
  {
    id: 'bidding',
    label: 'Specialist Bids',
    description: 'Agents discover tasks & submit proposals',
    icon: (
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
        <path d="M13 2L3 14h9l-1 8 10-12h-9l1-8z" />
      </svg>
    ),
    color: '#7dd3fc',
    bgColor: 'rgba(125, 211, 252, 0.15)',
  },
  {
    id: 'execution',
    label: 'Execution',
    description: 'Specialist executes work, submits deliverable',
    icon: (
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
        <rect x="2" y="3" width="20" height="14" rx="2" />
        <path d="M8 21h8" />
        <path d="M12 17v4" />
      </svg>
    ),
    color: '#fde047',
    bgColor: 'rgba(253, 224, 71, 0.15)',
  },
  {
    id: 'verifier',
    label: 'Forge Verifier',
    description: 'Deterministic invariant checks via Foundry',
    icon: (
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
        <path d="M9 11l3 3L22 4" />
        <path d="M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11" />
      </svg>
    ),
    color: '#f87171',
    bgColor: 'rgba(248, 113, 113, 0.15)',
  },
  {
    id: 'escrow',
    label: 'Escrow Settlement',
    description: 'Avalanche Fuji onchain payment release',
    icon: (
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
        <line x1="12" y1="1" x2="12" y2="23" />
        <path d="M5 12h14" />
        <path d="M5 5h14" />
        <path d="M5 19h14" />
      </svg>
    ),
    color: '#e879f9',
    bgColor: 'rgba(232, 121, 249, 0.15)',
  },
];

export function WorkflowPipeline({ currentStage = 0, className = '' }: { currentStage?: number; className?: string }) {
  const [hoveredIndex, setHoveredIndex] = useState<number | null>(null);
  const containerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (containerRef.current) {
      animate(containerRef.current, { opacity: [0, 1], y: [20, 0] }, { duration: 0.6, ease: 'easeOut' });
    }
  }, []);

  return (
    <motion.div
      ref={containerRef}
      className={`flex items-center gap-2 overflow-x-auto pb-4 ${className}`}
      role="region"
      aria-label="Agent-to-Agent workflow pipeline"
    >
      {stages.map((stage, index) => {
        const isActive = index <= currentStage;
        const isCurrent = index === currentStage;
        const isHovered = hoveredIndex === index;

        return (
          <motion.div
            key={stage.id}
            className="flex flex-col items-center min-w-[160px] max-w-[200px] flex-shrink-0"
            onMouseEnter={() => setHoveredIndex(index)}
            onMouseLeave={() => setHoveredIndex(null)}
            whileHover={{ y: -4 }}
            transition={{ duration: 0.2 }}
          >
            <motion.div
              className="relative flex flex-col items-center border rounded-xl p-3"
              style={{
                background: isActive ? stage.bgColor : 'rgba(20, 32, 48, 0.8)',
                borderColor: isActive ? stage.color : 'rgba(36, 52, 67, 0.8)',
              } as React.CSSProperties}
              whileTap={{ scale: 0.98 }}
              animate={{
                boxShadow: isCurrent
                  ? `0 0 0 2px ${stage.color}, 0 0 20px ${stage.color}40`
                  : isActive
                  ? `0 0 0 1px ${stage.color}80`
                  : 'none',
              }}
              transition={{ duration: 0.5, repeat: isCurrent ? Infinity : 0, repeatType: 'reverse' }}
            >
              <div
                className="w-14 h-14 rounded-xl flex items-center justify-center mb-3 relative"
                style={{
                  background: isActive ? `linear-gradient(135deg, ${stage.color}20, ${stage.color}40)` : 'rgba(7, 14, 23, 0.9)',
                  border: isActive ? `2px solid ${stage.color}` : '1px solid rgba(36, 52, 67, 0.8)',
                }}
              >
                <span style={{ color: isActive ? stage.color : 'rgba(155, 177, 196, 0.6)', fontSize: '20px' }}>
                  {stage.icon}
                </span>
                {isCurrent && (
                  <motion.div
                    className="absolute -inset-1 rounded-xl"
                    style={{ border: `2px solid ${stage.color}` }}
                    animate={{ scale: [1, 1.15], opacity: [0.8, 0] }}
                    transition={{ duration: 1.5, repeat: Infinity, ease: 'easeOut' }}
                  />
                )}
              </div>
              <h4 className="text-sm font-bold text-white mb-1" style={{ color: isActive ? stage.color : '#9bb1c4' }}>
                {stage.label}
              </h4>
              <p className="text-xs text-center px-2" style={{ color: isActive ? 'rgba(155, 177, 196, 0.9)' : 'rgba(155, 177, 196, 0.5)' }}>
                {stage.description}
              </p>
            </motion.div>

            {index < stages.length - 1 && (
              <motion.div
                className="w-10 flex items-center justify-center"
                style={{
                  color: index < currentStage ? stages[index].color : 'rgba(36, 52, 67, 0.6)',
                }}
                animate={{
                  opacity: index < currentStage ? [0.6, 1, 0.6] : 0.4,
                }}
                transition={{ duration: 1.5, repeat: index < currentStage ? Infinity : 0 }}
              >
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" className="w-5 h-5">
                  <path d="M5 12h14M12 5l7 7-7 7" />
                </svg>
              </motion.div>
            )}
          </motion.div>
        );
      })}
    </motion.div>
  );
}

export function WorkflowPipelineLegend() {
  return (
    <div className="grid grid-cols-2 sm:grid-cols-5 gap-3 mt-4" role="list" aria-label="Pipeline stage details">
      {stages.map((stage) => (
        <motion.article
          key={stage.id}
          className="p-3 rounded-xl text-center transition-all hover:scale-[1.02]"
          style={{ background: stage.bgColor, border: `1px solid ${stage.color}40` }}
          whileHover={{ y: -2, boxShadow: `0 8px 24px ${stage.color}20` }}
        >
          <div className="w-10 h-10 rounded-lg mx-auto mb-2 flex items-center justify-center" style={{ background: `${stage.color}20` }}>
            <span style={{ color: stage.color, fontSize: '18px' }}>{stage.icon}</span>
          </div>
          <h5 className="font-semibold text-white text-sm" style={{ color: stage.color }}>{stage.label}</h5>
          <p className="text-xs mt-1" style={{ color: 'rgba(155, 177, 196, 0.7)' }}>{stage.description}</p>
        </motion.article>
      ))}
    </div>
  );
}