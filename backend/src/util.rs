//! Small shared helpers: AVAX<->wei conversions and keccak256 hashing.

use alloy::primitives::{U256, keccak256};
use sha3::{Digest, Keccak256};

/// Number of wei in one AVAX.
pub const WEI_PER_AVAX: u128 = 1_000_000_000_000_000_000;

/// Formats a wei amount as a decimal AVAX string with up to 18 decimals,
/// trailing zeros trimmed (e.g. 100000000000000000 -> "0.1").
pub fn format_avax(wei: U256) -> String {
    let div = U256::from(WEI_PER_AVAX);
    let whole = wei / div;
    let rem = wei % div;
    if rem.is_zero() {
        return whole.to_string();
    }
    // rem < 1e18, so it always fits in a u128 limb.
    let frac = rem.as_limbs()[0] as u128;
    let frac_str = format!("{frac:018}");
    let trimmed = frac_str.trim_end_matches('0');
    format!("{whole}.{trimmed}")
}

/// Parses a decimal AVAX string (e.g. "0.1", "2", "0.000000000000000001")
/// into wei. Errors on malformed input or amounts that do not fit in 256 bits.
pub fn parse_avax(s: &str) -> Result<U256, String> {
    let s = s.trim();
    if s.is_empty() {
        return Err("empty amount".to_string());
    }
    let (int_part, frac_part) = match s.split_once('.') {
        Some((i, f)) => (i, f),
        None => (s, ""),
    };
    if int_part.is_empty() && frac_part.is_empty() {
        return Err(format!("invalid AVAX amount: {s}"));
    }
    if frac_part.len() > 18 {
        return Err(format!("invalid AVAX amount (more than 18 decimals): {s}"));
    }
    let whole: u128 = if int_part.is_empty() {
        0
    } else {
        int_part
            .parse::<u128>()
            .map_err(|_| format!("invalid AVAX amount: {s}"))?
    };
    let frac: u128 = if frac_part.is_empty() {
        0
    } else {
        let padded = format!("{frac_part:0<18}");
        padded
            .parse::<u128>()
            .map_err(|_| format!("invalid AVAX amount: {s}"))?
    };
    let wei = whole
        .checked_mul(WEI_PER_AVAX)
        .and_then(|v| v.checked_add(frac))
        .ok_or_else(|| format!("AVAX amount too large: {s}"))?;
    Ok(U256::from(wei))
}

/// keccak256 of UTF-8 content, hex-encoded with 0x prefix.
/// Matches `cast keccak` / viem `keccak256(toBytes(text))` / web3.py
/// `Web3.keccak(text=...)` as required by the contracts.
pub fn keccak_hex(content: &str) -> String {
    format!("0x{}", hex::encode(keccak256(content.as_bytes())))
}

/// keccak256 of UTF-8 content as a raw bytes32 (for contract calls).
pub fn keccak_bytes(content: &str) -> [u8; 32] {
    *keccak256(content.as_bytes())
}

/// Keccak-256 (the Ethereum hash, not SHA3-256) of arbitrary bytes.
pub fn keccak256_of(data: &[u8]) -> [u8; 32] {
    let mut hasher = Keccak256::new();
    hasher.update(data);
    let out = hasher.finalize();
    let mut buf = [0u8; 32];
    buf.copy_from_slice(&out);
    buf
}

/// Deterministic synthetic tx hash for the simulated ledger:
/// keccak256("sim:<nonce>:<salt>") so every simulated transaction
/// gets a stable, unique-looking hash.
pub fn simulated_tx_hash(nonce: u64, salt: &str) -> String {
    let data = format!("sim:{nonce}:{salt}");
    format!("0x{}", hex::encode(keccak256_of(data.as_bytes())))
}

/// Snowtrace URL for a tx hash on Fuji testnet.
pub fn snowtrace_tx_url(tx_hash: &str) -> String {
    format!("https://testnet.snowtrace.io/tx/{tx_hash}")
}

/// Snowtrace URL for an address on Fuji testnet.
pub fn snowtrace_address_url(address: &str) -> String {
    format!("https://testnet.snowtrace.io/address/{address}")
}

/// RFC3339 timestamp with millisecond precision and Z suffix,
/// matching CONTEXT.md ("2026-12-18T12:00:00.000Z").
pub fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avax_formatting() {
        assert_eq!(format_avax(U256::from(0u64)), "0");
        assert_eq!(format_avax(U256::from(WEI_PER_AVAX)), "1");
        assert_eq!(format_avax(U256::from(WEI_PER_AVAX / 10)), "0.1");
        assert_eq!(
            format_avax(U256::from(2 * WEI_PER_AVAX + WEI_PER_AVAX / 2)),
            "2.5"
        );
        assert_eq!(format_avax(U256::from(1u64)), "0.000000000000000001");
        assert_eq!(
            format_avax(U256::from(1_500_000_000_000_000_000u128)),
            "1.5"
        );
    }

    #[test]
    fn avax_parsing() {
        assert_eq!(parse_avax("0.1").unwrap(), U256::from(WEI_PER_AVAX / 10));
        assert_eq!(parse_avax("1").unwrap(), U256::from(WEI_PER_AVAX));
        assert_eq!(
            parse_avax("2.5").unwrap(),
            U256::from(2 * WEI_PER_AVAX + WEI_PER_AVAX / 2)
        );
        assert_eq!(
            parse_avax("0.000000000000000001").unwrap(),
            U256::from(1u64)
        );
        assert!(parse_avax("").is_err());
        assert!(parse_avax("abc").is_err());
        assert!(parse_avax("0.1234567890123456789").is_err());
        assert!(parse_avax("-1").is_err());
    }

    #[test]
    fn avax_roundtrip() {
        for amount in ["0.0001", "0.5", "3", "10.25", "0.001"] {
            assert_eq!(format_avax(parse_avax(amount).unwrap()), amount);
        }
    }

    #[test]
    fn keccak_matches_known_vector() {
        // keccak256("") = c5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470
        assert_eq!(
            keccak_hex(""),
            "0xc5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470"
        );
        // keccak256("hello") sanity: 64 hex chars, 0x prefix.
        let h = keccak_hex("hello");
        assert!(h.starts_with("0x"));
        assert_eq!(h.len(), 66);
    }

    #[test]
    fn simulated_hashes_are_stable_and_unique() {
        let a = simulated_tx_hash(1, "x");
        let b = simulated_tx_hash(1, "x");
        let c = simulated_tx_hash(2, "x");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a.starts_with("0x"));
    }
}
