use anyhow::Result;
use reqwest::Client;
use serde_json::{json, Value};
use std::time::Instant;
use log::{info, warn};
use futures::stream::{self, StreamExt};

use crate::config::ChainConfig;
use crate::types::TokenHolding;

const NATIVE_SUI_TYPE: &str = "0x2::sui::SUI";

pub async fn fetch_tokens(
    client: &Client,
    chain_name: &str,
    chain_config: &ChainConfig,
    ) -> Result<Vec<TokenHolding>> {
    info!("[SUI] Fetching tokens for {} from {}", chain_name, chain_config.base_url);

    let owner = &chain_config.wallet_address;
    let rpc_url = &chain_config.base_url;

    // Get aggregated balances
    let t0 = Instant::now();
    let balances = get_all_balances(client, rpc_url, owner).await.unwrap_or_default();
    info!("[SUI] suix_getAllBalances returned {} entries in {:?}", balances.len(), t0.elapsed());

    // Build vector of coin entries we plan to process
    let mut coin_entries: Vec<(String, String)> = Vec::with_capacity(balances.len());
    for bal in balances {
        let coin_type = bal
            .get("coinType")
            .or_else(|| bal.get("coin_type"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        // Respect return_native flag
        if !chain_config.return_native && coin_type.eq_ignore_ascii_case(NATIVE_SUI_TYPE) {
            continue;
        }

        let total_balance = match bal.get("totalBalance").or_else(|| bal.get("total_balance")) {
            Some(v) => {
                if let Some(s) = v.as_str() { s.to_string() }
                else if let Some(u) = v.as_u64() { u.to_string() }
                else { "0".to_string() }
            }
            None => "0".to_string(),
        };

        // Fetch metadata for symbol/decimals if available
        coin_entries.push((coin_type, total_balance));
    }

    // Fetch metadata in parallel with bounded concurrency
    let concurrency = 8usize;
    let client_ref = client.clone();
    let rpc = rpc_url.to_string();

    let meta_results: Vec<(String, String, String, String, u32)> = stream::iter(coin_entries.into_iter())
        .map(|(coin_type, total_balance)| {
            let client = client_ref.clone();
            let rpc_url = rpc.clone();
            async move {
                let t_meta = Instant::now();
                match get_coin_metadata(&client, &rpc_url, &coin_type).await {
                    Ok((name, symbol, decimals)) => {
                info!("[SUI] Metadata OK for coinType={} (symbol={}, decimals={}) in {:?}", &coin_type, &symbol, decimals, t_meta.elapsed());
                        (coin_type, total_balance, name, symbol, decimals)
                    }
                    Err(e) => {
                warn!("[SUI] Metadata missing for coinType={} ({}), fallback in {:?}", &coin_type, e, t_meta.elapsed());
                        let fallback_name = format!("Token {}", abbreviate_type(&coin_type));
                        let symbol = abbreviate_symbol(&coin_type);
                        (coin_type, total_balance, fallback_name, symbol, 9u32)
                    }
                }
            }
        })
        .buffer_unordered(concurrency)
        .collect()
        .await;

    // Build final tokens with blacklist check and formatting
    let mut tokens: Vec<TokenHolding> = Vec::with_capacity(meta_results.len());
    for (coin_type, total_balance, name, symbol, decimals) in meta_results {
        // Blacklist by coin type string or symbol
        let blacklisted = chain_config
            .blacklisted_tokens
            .iter()
            .any(|b| b.eq_ignore_ascii_case(&coin_type) || b.eq_ignore_ascii_case(&symbol));
        if blacklisted {
            info!("[SUI] Skipping blacklisted token coinType={} symbol={}", coin_type, symbol);
            continue;
        }

        // Image selection: config token_images key by coin type
        let image_url = chain_config
            .token_images
            .get(&coin_type)
            .cloned()
            .or_else(|| Some(chain_config.fallback_image_url.clone()));

        let amount_u128: u128 = total_balance.parse::<u128>().unwrap_or(0);
        let balance_str = format_amount(amount_u128, decimals);

        tokens.push(TokenHolding {
            token_name: name,
            token_symbol: symbol,
            token_address: Some(coin_type),
            balance: balance_str,
            decimals,
            network: "sui-testnet".to_string(),
            image_url,
            token_type: "Coin".to_string(),
        });
    }

    info!("[SUI] {}: Produced {} tokens in {:?}", chain_name, tokens.len(), t0.elapsed());
    Ok(tokens)
}

async fn get_all_balances(client: &Client, rpc_url: &str, owner: &str) -> Result<Vec<Value>> {
    let payload = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "suix_getAllBalances",
        "params": [owner],
    });

    let t = Instant::now();
    let resp = client
        .post(rpc_url)
        .json(&payload)
        .send()
        .await?;
    let status = resp.status();
    let json: Value = resp.json().await?;
    info!("[SUI] RPC suix_getAllBalances status={} in {:?}", status, t.elapsed());
    let arr = json.get("result").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    Ok(arr)
}

async fn get_coin_metadata(client: &Client, rpc_url: &str, coin_type: &str) -> Result<(String, String, u32)> {
    let payload = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "suix_getCoinMetadata",
        "params": [coin_type],
    });

    let t = Instant::now();
    let resp = client
        .post(rpc_url)
        .json(&payload)
        .send()
        .await?;
    let status = resp.status();
    let json: Value = resp.json().await?;
    info!("[SUI] RPC suix_getCoinMetadata status={} for coinType={} in {:?}", status, coin_type, t.elapsed());
    let md = json.get("result").and_then(|v| v.as_object()).ok_or_else(|| anyhow::anyhow!("No metadata"))?;
    let name = md.get("name").and_then(|v| v.as_str()).unwrap_or("Unknown").to_string();
    let symbol = md.get("symbol").and_then(|v| v.as_str()).unwrap_or("UNK").to_string();
    let decimals = md.get("decimals").and_then(|v| v.as_u64()).unwrap_or(9) as u32;
    Ok((name, symbol, decimals))
}

fn abbreviate_type(coin_type: &str) -> String {
    if coin_type.len() <= 12 { return coin_type.to_string(); }
    format!("{}…{}", &coin_type[..8], &coin_type[coin_type.len().saturating_sub(4)..])
}

fn abbreviate_symbol(coin_type: &str) -> String {
    // Use last path element after '::' as pseudo-symbol
    coin_type.split("::").last().unwrap_or("TOK").chars().take(6).collect::<String>().to_uppercase()
}

fn format_amount(amount: u128, decimals: u32) -> String {
    if decimals == 0 { return amount.to_string(); }
    let mut s = amount.to_string();
    let d = decimals as usize;
    if s.len() <= d {
        let zeros = "0".repeat(d - s.len() + 1);
        s = format!("{}{}", zeros, s);
    }
    let (int_part, frac_part) = s.split_at(s.len() - d);
    let frac_trimmed = frac_part.trim_end_matches('0');
    if frac_trimmed.is_empty() {
        int_part.to_string()
    } else {
        format!("{}.{}", int_part.trim_start_matches('0').if_empty_then("0"), frac_trimmed)
    }
}

trait IfEmptyStr {
    fn if_empty_then(self, fallback: &str) -> String;
}

impl IfEmptyStr for &str {
    fn if_empty_then(self, fallback: &str) -> String {
        if self.is_empty() { fallback.to_string() } else { self.to_string() }
    }
}

