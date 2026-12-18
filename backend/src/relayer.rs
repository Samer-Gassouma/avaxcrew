use crate::{chain, config::Config};
use std::time::Duration;

pub struct Relayer(pub Config);

impl Relayer {
    pub async fn block_number(&self) -> Option<u64> {
        tokio::time::timeout(Duration::from_secs(5), chain::block_number(&self.0))
            .await
            .ok()
            .flatten()
    }
}
