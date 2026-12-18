//! In-memory mission store.
//!
//! Missions live for the lifetime of the process (the marketplace backend is
//! a live orchestrator, not a persistence layer). Each mission keeps its own
//! ordered event log with per-mission sequence numbers so the API can replay
//! `?after=<seq>` and WebSockets can send snapshot + deltas.

use std::collections::HashMap;
use std::sync::RwLock;

use alloy::primitives::Address;

use crate::events::EventBus;
use crate::types::{
    ChainRef, LedgerEntry, MercuryEvent, Mission, MissionMode, MissionPhase, TaskInfo, TaskKind,
};
use crate::util::{now_iso, snowtrace_tx_url};

#[derive(Clone)]
pub struct Store {
    /// Missions in creation order; listing reverses for "newest first".
    missions: std::sync::Arc<RwLock<Vec<Mission>>>,
    by_id: std::sync::Arc<RwLock<HashMap<String, usize>>>,
    next_mission: std::sync::Arc<std::sync::atomic::AtomicU64>,
    bus: std::sync::Arc<EventBus>,
}

impl Store {
    pub fn new(bus: std::sync::Arc<EventBus>) -> Self {
        Store {
            missions: std::sync::Arc::new(RwLock::new(Vec::new())),
            by_id: std::sync::Arc::new(RwLock::new(HashMap::new())),
            next_mission: std::sync::atomic::AtomicU64::new(1).into(),
            bus,
        }
    }

    /// Allocates the next local mission id ("m_01", "m_02", ...).
    pub fn next_mission_id(&self) -> String {
        let n = self
            .next_mission
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        format!("m_{n:02}")
    }

    pub fn insert(&self, mission: Mission) {
        let mut list = self
            .missions
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut idx = self
            .by_id
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        idx.insert(mission.id.clone(), list.len());
        list.push(mission);
    }

    pub fn get(&self, id: &str) -> Option<Mission> {
        let i = *self
            .by_id
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(id)?;
        let list = self
            .missions
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        list.get(i).cloned()
    }

    /// Missions, newest first.
    pub fn list(&self) -> Vec<Mission> {
        let list = self
            .missions
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        list.iter().rev().cloned().collect()
    }

    /// Runs `f` over the mission, then bumps `updatedAt` and persists.
    pub fn update(&self, id: &str, f: impl FnOnce(&mut Mission)) -> Option<Mission> {
        let idx = {
            let idx = self
                .by_id
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            idx.get(id).copied()?
        };
        let mut list = self
            .missions
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mission = list.get_mut(idx)?;
        f(mission);
        mission.updated_at = now_iso();
        Some(mission.clone())
    }

    /// Appends an event to the mission log (assigning the per-mission seq),
    /// publishes it on the bus, and — if the event carries a chain ref —
    /// appends a ledger entry.
    #[allow(clippy::too_many_arguments)]
    pub fn emit(
        &self,
        mission_id: &str,
        event_type: &str,
        actor: &str,
        message: String,
        data: serde_json::Value,
        task_id: Option<u64>,
        chain: Option<ChainRef>,
        ledger: Option<LedgerEntry>,
    ) {
        let ev = self
            .update(mission_id, |m| {
                let seq = m.events.len() as u64 + 1;
                let event = MercuryEvent {
                    seq,
                    mission_id: m.id.clone(),
                    event_type: event_type.to_string(),
                    timestamp: now_iso(),
                    actor: actor.to_string(),
                    message,
                    task_id,
                    chain: chain.clone(),
                    data,
                };
                if let Some(entry) = ledger {
                    m.ledger.push(entry);
                }
                m.events.push(event);
            })
            .and_then(|m| m.events.last().cloned());

        if let Some(ev) = ev {
            self.bus.publish(ev);
        }
    }

    /// Emits an event caused by an onchain transaction: builds the chain ref
    /// and the matching ledger entry automatically.
    #[allow(clippy::too_many_arguments)]
    pub fn emit_onchain(
        &self,
        mission_id: &str,
        event_type: &str,
        actor: &str,
        message: String,
        data: serde_json::Value,
        task_id: Option<u64>,
        tx_hash: &str,
        block_number: Option<u64>,
        from: Address,
        to: Option<Address>,
        value_avax: &str,
    ) {
        let chain = ChainRef {
            tx_hash: tx_hash.to_string(),
            snowtrace_url: snowtrace_tx_url(tx_hash),
            block_number,
        };
        let entry = LedgerEntry {
            step: event_type.to_string(),
            tx_hash: tx_hash.to_string(),
            snowtrace_url: snowtrace_tx_url(tx_hash),
            block_number,
            from: format!("{from:?}"),
            to: to.map(|a| format!("{a:?}")),
            value_avax: value_avax.to_string(),
            timestamp: now_iso(),
        };
        self.emit(
            mission_id,
            event_type,
            actor,
            message,
            data,
            task_id,
            Some(chain),
            Some(entry),
        );
    }

    /// Events with seq greater than `after`.
    pub fn events_after(&self, id: &str, after: u64) -> Option<Vec<MercuryEvent>> {
        self.get(id)
            .map(|m| m.events.into_iter().filter(|e| e.seq > after).collect())
    }

    pub fn find_task(&self, mission: &Mission, task_id: u64) -> Option<TaskInfo> {
        mission.tasks.iter().find(|t| t.task_id == task_id).cloned()
    }

    /// Updates one task inside the mission's task list.
    pub fn update_task(
        &self,
        mission_id: &str,
        task_id: u64,
        f: impl FnOnce(&mut TaskInfo),
    ) -> Option<Mission> {
        self.update(mission_id, |m| {
            if let Some(t) = m.tasks.iter_mut().find(|t| t.task_id == task_id) {
                f(t);
            }
        })
    }

    /// Appends a new task to the mission's plan (stored before it is created onchain).
    pub fn push_task(&self, mission_id: &str, task: TaskInfo) -> Option<Mission> {
        self.update(mission_id, |m| m.tasks.push(task))
    }

    /// Sets the mission phase.
    pub fn set_phase(&self, mission_id: &str, phase: MissionPhase) -> Option<Mission> {
        self.update(mission_id, |m| m.phase = phase)
    }
}

/// Builds the default task plan for a mission mode. Mode A: audit + remediate.
/// Mode B: research + develop + verify.
pub fn plan_tasks(mode: MissionMode) -> Vec<(TaskKind, String)> {
    match mode {
        MissionMode::Audit => vec![
            (
                TaskKind::Audit,
                "Audit the target contract and write a Foundry invariant test proving the issue"
                    .to_string(),
            ),
            (
                TaskKind::Remediate,
                "Propose a minimal patch that fixes the proven finding without breaking behaviour"
                    .to_string(),
            ),
        ],
        MissionMode::Mission => vec![
            (
                TaskKind::Research,
                "Research the subject and produce a structured report with sources".to_string(),
            ),
            (
                TaskKind::Develop,
                "Build the requested artifact based on the research".to_string(),
            ),
            (
                TaskKind::Verify,
                "Independently verify the artifact against the mission requirements".to_string(),
            ),
        ],
    }
}

/// Maps a task kind to a short label used in logs.
pub fn task_kind_label(kind: TaskKind) -> &'static str {
    match kind {
        TaskKind::Research => "research",
        TaskKind::Audit => "audit",
        TaskKind::Develop => "develop",
        TaskKind::Remediate => "remediate",
        TaskKind::Verify => "verify",
    }
}
