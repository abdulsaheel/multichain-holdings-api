use anyhow::Result;
use reqwest::Client;
use serde_json::Value;

use crate::config::ChainConfig;
use crate::types::TokenHolding;

// Routescan aggregates balances across EVM chains; we map items to TokenHolding.
// For native balances, we use the blockchain/all endpoint and choose the instance matching chain_id when provided.

pub async fn fetch_tokens(
    client: &Client,
    chain_name: &str,
    chain_config: &ChainConfig,
) -> Result<Vec<TokenHolding>> {
    let address = &chain_config.wallet_address;
    let mut tokens: Vec<TokenHolding> = Vec::new();

    // Native token via blockchain/all
    if chain_config.return_native {
        if let Ok(native) = fetch_native_balance(client, address, chain_name, chain_config).await {
            let blacklisted = chain_config
                .blacklisted_tokens
                .iter()
                .any(|b| b.eq_ignore_ascii_case(&native.token_symbol));
            if !blacklisted { tokens.push(native); }
        }
    }

    // ERC20 holdings across chains
    let holdings_url = format!(
        "https://cdn.testnet.routescan.io/api/evm/all/address/{}/erc20-holdings",
        address
    );
    let resp = client.get(&holdings_url).send().await?;
    if resp.status().is_success() {
        let json: Value = resp.json().await?;
        if let Some(items) = json.get("items").and_then(|v| v.as_array()) {
            for item in items {
                // If chain_id is configured, filter items to that chain only
                if let Some(expected_chain_id) = chain_config.chain_id.as_ref() {
                    let item_chain_id = item.get("chainId").and_then(|v| v.as_str()).unwrap_or("");
                    if item_chain_id != expected_chain_id { continue; }
                }
                if let Some(th) = parse_holding_item(item, chain_name, chain_config) {
                    let blacklisted = chain_config
                        .blacklisted_tokens
                        .iter()
                        .any(|b| b.eq_ignore_ascii_case(&th.token_symbol) || th.token_address.as_ref().map(|a| b.eq_ignore_ascii_case(a)).unwrap_or(false));
                    if !blacklisted {
                        tokens.push(th);
                    }
                }
            }
        }
    }

    Ok(tokens)
}

async fn fetch_native_balance(client: &Client, address: &str, chain_name: &str, chain_config: &ChainConfig) -> Result<TokenHolding> {
    let url = format!(
        "https://cdn.testnet.routescan.io/api/blockchain/all/address/{}",
        address
    );
    let resp = client.get(&url).send().await?;
    let json: Value = resp.json().await?;

    // Default ETH 18 decimals; adjust if instance chain_id known and differs.
    let symbol = json
        .get("balance").and_then(|b| b.get("symbol")).and_then(|v| v.as_str()).unwrap_or("ETH").to_string();
    let value = json
        .get("balance").and_then(|b| b.get("value")).and_then(|v| v.as_str()).unwrap_or("0");

    // If specific chain_id provided in config, try match instance for per-chain balance.
    let readable = if let Some(chain_id) = chain_config.chain_id.as_ref() {
        if let Some(instances) = json.get("instances").and_then(|v| v.as_array()) {
            if let Some(instance) = instances.iter().find(|inst| inst.get("chainId").and_then(|v| v.as_str()).unwrap_or("") == chain_id) {
                if let Some(bal_str) = instance
                    .get("data").and_then(|d| d.get("evmBalance")).and_then(|e| e.get("balance")).and_then(|v| v.as_str()) {
                    bal_str.to_string()
                } else { value.to_string() }
            } else { value.to_string() }
        } else { value.to_string() }
    } else { value.to_string() };

    Ok(TokenHolding {
        token_name: native_name_for_symbol(&symbol),
        token_symbol: symbol.clone(),
        token_address: None,
        balance: wei_to_readable(&readable, 18),
        decimals: 18,
        network: chain_name.to_string(),
        image_url: Some(chain_config.fallback_image_url.clone()),
        token_type: "Native".to_string(),
    })
}

fn parse_holding_item(item: &Value, chain_name: &str, chain_config: &ChainConfig) -> Option<TokenHolding> {
    let token = item.get("token")?;
    let symbol = token.get("symbol")?.as_str()?.to_string();
    let name = token.get("name").and_then(|v| v.as_str()).unwrap_or(&symbol).to_string();
    let decimals = token.get("decimals").and_then(|v| v.as_u64()).unwrap_or(18) as u32;
    let token_address = item.get("tokenAddress")?.as_str()?.to_string();
    let holder_balance = item.get("holderBalance")?.as_str().unwrap_or("0");

    // Prefer configured image, else skip (Routescan provides icons per token sometimes, but not uniform)
    let image_url = chain_config
        .token_images
        .get(&token_address)
        .cloned()
        .or_else(|| Some(chain_config.fallback_image_url.clone()));

    Some(TokenHolding {
        token_name: name,
        token_symbol: symbol,
        token_address: Some(token_address),
        balance: units_to_readable(holder_balance, decimals),
        decimals,
        network: chain_name.to_string(),
        image_url,
        token_type: "ERC20".to_string(),
    })
}

fn wei_to_readable(wei_str: &str, decimals: u32) -> String { units_to_readable(wei_str, decimals) }

fn units_to_readable(amount_str: &str, decimals: u32) -> String {
    if decimals == 0 { return amount_str.to_string(); }
    let mut s = amount_str.trim_start_matches('+').to_string();
    if s.is_empty() { return "0".to_string(); }
    if !s.chars().all(|c| c.is_ascii_digit()) { return "0".to_string(); }
    let d = decimals as usize;
    if s.len() <= d {
        let zeros = "0".repeat(d - s.len() + 1);
        s = format!("{}{}", zeros, s);
    }
    let (int_part, frac_part) = s.split_at(s.len() - d);
    let frac_trimmed = frac_part.trim_end_matches('0');
    if frac_trimmed.is_empty() { int_part.to_string() } else { format!("{}.{}", int_part, frac_trimmed) }
}

fn native_name_for_symbol(symbol: &str) -> String {
    match symbol.to_uppercase().as_str() {
        "ETH" => "Ethereum".to_string(),
        "MNT" => "Mantle".to_string(),
        _ => symbol.to_uppercase().to_string(),
    }
}

