use anyhow::Result;
use reqwest::Client;
use serde_json::Value;

use crate::config::ChainConfig;
use crate::types::TokenHolding;

// Mempool.space testnet4 address API returns chain and mempool stats with satoshi sums.
// We compute on-chain confirmed balance as funded_txo_sum - spent_txo_sum.
// Optionally, you could include mempool deltas, but we keep it simple and stable.

pub async fn fetch_tokens(
    client: &Client,
    chain_name: &str,
    chain_config: &ChainConfig,
) -> Result<Vec<TokenHolding>> {
    let addr = chain_config.wallet_address.trim();
    let base = chain_config.base_url.trim_end_matches('/');
    let url = format!("{}/address/{}", base, addr);

    let mut tokens: Vec<TokenHolding> = Vec::new();

    if chain_config.return_native {
        let resp = client.get(&url).send().await?;
        if !resp.status().is_success() {
            return Ok(tokens);
        }
        let json: Value = resp.json().await?;

        let chain_stats = json.get("chain_stats").and_then(|v| v.as_object());
        let funded = chain_stats
            .and_then(|o| o.get("funded_txo_sum"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0u64) as u128;
        let spent = chain_stats
            .and_then(|o| o.get("spent_txo_sum"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0u64) as u128;
        let sats = funded.saturating_sub(spent);

        let balance_btc = sats_to_btc_string(sats);

        // Blacklist by symbol if needed (e.g., BTC/tBTC)
        let blacklisted = chain_config
            .blacklisted_tokens
            .iter()
            .any(|b| b.eq_ignore_ascii_case("BTC") || b.eq_ignore_ascii_case("TBTC"));
        if !blacklisted {
            tokens.push(TokenHolding {
                token_name: "Bitcoin Testnet".to_string(),
                token_symbol: "tBTC".to_string(),
                token_address: None,
                balance: balance_btc,
                decimals: 8,
                network: chain_name.to_string(),
                image_url: Some(chain_config.fallback_image_url.clone()),
                token_type: "Native".to_string(),
            });
        }
    }

    Ok(tokens)
}

fn sats_to_btc_string(sats: u128) -> String {
    let decimals: u32 = 8;
    if sats == 0 { return "0".to_string(); }
    let mut s = sats.to_string();
    let d = decimals as usize;
    if s.len() <= d {
        let zeros = "0".repeat(d - s.len() + 1);
        s = format!("{}{}", zeros, s);
    }
    let (int_part, frac_part) = s.split_at(s.len() - d);
    let frac_trimmed = frac_part.trim_end_matches('0');
    if frac_trimmed.is_empty() { int_part.to_string() } else { format!("{}.{}", int_part, frac_trimmed) }
}

