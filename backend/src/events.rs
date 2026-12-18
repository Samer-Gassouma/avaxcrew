//! Mission event bus.
//!
//! Every mission update is published as a [`MercuryEvent`] on a tokio
//! broadcast channel. WebSocket handlers subscribe to this bus and filter
//! by mission id. The mission store owns the canonical per-mission event log
//! (with per-mission sequence numbers) used for snapshot + replay.

use tokio::sync::broadcast;

use crate::types::MercuryEvent;

/// Global fan-out of MercuryEvents. Lossy: if a subscriber lags beyond the
/// ring buffer, it receives `Lagged` and re-reads from the store instead.
pub struct EventBus {
    tx: broadcast::Sender<MercuryEvent>,
}

impl EventBus {
    /// Capacity is the ring-buffer size for the broadcast channel.
    pub fn new(capacity: usize) -> Self {
        let (tx, _rx) = broadcast::channel(capacity);
        EventBus { tx }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<MercuryEvent> {
        self.tx.subscribe()
    }

    /// Publishes an event. No-op if there are no subscribers.
    pub fn publish(&self, event: MercuryEvent) {
        let _ = self.tx.send(event);
    }

    pub fn receiver_count(&self) -> usize {
        self.tx.receiver_count()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new(4096)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::MercuryEvent;
    use serde_json::json;

    fn ev(id: &str) -> MercuryEvent {
        MercuryEvent {
            seq: 1,
            mission_id: id.to_string(),
            event_type: "agent.log".to_string(),
            timestamp: "2026-12-18T12:00:00.000Z".to_string(),
            actor: "system".to_string(),
            message: "hello".to_string(),
            task_id: None,
            chain: None,
            data: json!({}),
        }
    }

    #[test]
    fn broadcast_reaches_all_subscribers() {
        let bus = EventBus::new(16);
        let mut a = bus.subscribe();
        let mut b = bus.subscribe();
        bus.publish(ev("m_01"));
        let ea = a.try_recv().unwrap();
        let eb = b.try_recv().unwrap();
        assert_eq!(ea.mission_id, "m_01");
        assert_eq!(eb.mission_id, "m_01");
    }

    #[test]
    fn no_subscribers_is_a_noop() {
        let bus = EventBus::new(16);
        bus.publish(ev("m_01"));
        let mut a = bus.subscribe();
        assert!(a.try_recv().is_err());
    }
}
