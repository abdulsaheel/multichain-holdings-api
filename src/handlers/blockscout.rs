use reqwest::Client;
use serde_json::Value;
use anyhow::Result;
use crate::config::ChainConfig;
use crate::types::TokenHolding;

pub async fn fetch_tokens(
    client: &Client,
    chain_name: &str,
    chain_config: &ChainConfig,
) -> Result<Vec<TokenHolding>> {
    println!("🔍 Fetching tokens for {} from {}", chain_name, chain_config.base_url);
    
    let mut holdings = Vec::new();
    let wallet_address = &chain_config.wallet_address;
    
    // If return_native is true, add native token balance first
    if chain_config.return_native {
        if let Ok(native_balance) = fetch_native_balance(client, chain_config, wallet_address).await {
            let is_blacklisted = chain_config
                .blacklisted_tokens
                .iter()
                .any(|b| b.eq_ignore_ascii_case(&native_balance.token_symbol));
            if !is_blacklisted {
                holdings.push(native_balance);
            }
        }
    }
    
    // Fetch ERC tokens using Blockscout API
    let tokens_url = format!(
        "{}/v2/addresses/{}/tokens?type=ERC-20,ERC-721,ERC-1155",
        chain_config.base_url,
        wallet_address
    );
    
    match client.get(&tokens_url).send().await {
        Ok(response) => {
            if response.status().is_success() {
                match response.json::<Value>().await {
                    Ok(json) => {
                        if let Some(items) = json.get("items").and_then(|v| v.as_array()) {
                            for item in items {
                                if let Some(token_holding) = parse_token_item(item, chain_name, chain_config) {
                                    // Blacklist filter: by token address or symbol
                                    let is_blacklisted = token_holding
                                        .token_address
                                        .as_ref()
                                        .map(|addr| chain_config.blacklisted_tokens.iter().any(|b| b.eq_ignore_ascii_case(addr)))
                                        .unwrap_or(false)
                                        || chain_config.blacklisted_tokens.iter().any(|b| b.eq_ignore_ascii_case(&token_holding.token_symbol));
                                    if !is_blacklisted {
                                        holdings.push(token_holding);
                                    }
                                }
                            }
                        }
                        println!("✅ {}: Found {} tokens", chain_name, holdings.len());
                    }
                    Err(e) => {
                        println!("❌ Failed to parse JSON for {}: {}", chain_name, e);
                        return Ok(Vec::new());
                    }
                }
            } else {
                println!("❌ HTTP error for {}: {}", chain_name, response.status());
                return Ok(Vec::new());
            }
        }
        Err(e) => {
            println!("❌ Request failed for {}: {}", chain_name, e);
            return Ok(Vec::new());
        }
    }
    
    Ok(holdings)
}

async fn fetch_native_balance(
    client: &Client,
    chain_config: &ChainConfig,
    wallet_address: &str,
) -> Result<TokenHolding> {
    let (native_name, native_symbol) = get_native_token_info(&chain_config.base_url);

    // Try to fetch native balance from Blockscout address endpoint
    let addr_url = format!(
        "{}/v2/addresses/{}",
        chain_config.base_url,
        wallet_address
    );

    let mut balance_readable = "0.0".to_string();
    if let Ok(resp) = client.get(&addr_url).send().await {
        if resp.status().is_success() {
            if let Ok(json) = resp.json::<Value>().await {
                // Try multiple shapes commonly seen in Blockscout variants
                // 1) coin_balance as string wei
                if let Some(coin_balance_str) = json.get("coin_balance").and_then(|v| v.as_str()) {
                    if let Ok(wei) = coin_balance_str.parse::<u128>() {
                        let val = wei as f64 / 10_f64.powi(18);
                        balance_readable = val.to_string();
                    }
                } else if let Some(balance_obj) = json.get("balance").and_then(|v| v.as_object()) {
                    // 2) balance.value
                    if let Some(val_str) = balance_obj.get("value").and_then(|v| v.as_str()) {
                        if let Ok(wei) = val_str.parse::<u128>() {
                            let val = wei as f64 / 10_f64.powi(18);
                            balance_readable = val.to_string();
                        }
                    }
                }
            }
        }
    }

    Ok(TokenHolding {
        token_name: native_name,
        token_symbol: native_symbol,
        token_address: None,
        balance: balance_readable,
        decimals: 18,
        network: extract_network_name(&chain_config.base_url),
        image_url: Some(chain_config.fallback_image_url.clone()),
        token_type: "Native".to_string(),
    })
}

fn parse_token_item(item: &Value, chain_name: &str, chain_config: &ChainConfig) -> Option<TokenHolding> {
    let token = item.get("token")?;
    let value_str = item.get("value")?.as_str()?;
    
    let name = token.get("name")?.as_str().unwrap_or("Unknown").to_string();
    let symbol = token.get("symbol")?.as_str().unwrap_or("UNK").to_string();
    let address_hash = token.get("address_hash")?.as_str().unwrap_or("").to_string();
    let decimals = token.get("decimals")?.as_str()?.parse::<u32>().unwrap_or(18);
    let token_type = token.get("type")?.as_str().unwrap_or("ERC-20").to_string();
    
    // Get image URL with priority: token_images override > blockscout icon_url > fallback_image_url
    let image_url = if let Some(custom_image) = chain_config.token_images.get(&address_hash) {
        // First priority: custom token image from config
        Some(custom_image.clone())
    } else if let Some(blockscout_image) = token.get("icon_url")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty()) {
        // Second priority: image from blockscout
        Some(blockscout_image.to_string())
    } else {
        // Third priority: fallback image
        Some(chain_config.fallback_image_url.clone())
    };
    
    // Parse balance based on token type
    let balance = if token_type == "ERC-20" {
        // For ERC-20 tokens, convert from wei to readable format
        if let Ok(balance_wei) = value_str.parse::<u128>() {
            let balance_readable = balance_wei as f64 / 10_f64.powi(decimals as i32);
            balance_readable.to_string()
        } else {
            value_str.to_string()
        }
    } else {
        // For NFTs, just use the count
        value_str.to_string()
    };
    
    Some(TokenHolding {
        token_name: name,
        token_symbol: symbol,
        token_address: Some(address_hash),
        balance,
        decimals,
        network: chain_name.to_string(),
        image_url,
        token_type,
    })
}

fn get_native_token_info(base_url: &str) -> (String, String) {
    if base_url.contains("arbitrum") {
        ("Ethereum".to_string(), "ETH".to_string())
    } else if base_url.contains("base") {
        ("Ethereum".to_string(), "ETH".to_string())
    } else if base_url.contains("optimism") {
        ("Ethereum".to_string(), "ETH".to_string())
    } else if base_url.contains("unichain") {
        ("Ethereum".to_string(), "ETH".to_string())
    } else {
        ("Ethereum".to_string(), "ETH".to_string())
    }
}

fn extract_network_name(base_url: &str) -> String {
    if base_url.contains("arbitrum") {
        "Arbitrum Sepolia".to_string()
    } else if base_url.contains("base") {
        "Base Sepolia".to_string()
    } else if base_url.contains("optimism") {
        "Optimism Sepolia".to_string()
    } else if base_url.contains("unichain") {
        "Unichain Sepolia".to_string()
    } else if base_url.contains("eth-sepolia") {
        "Ethereum Sepolia".to_string()
    } else {
        "Unknown Network".to_string()
    }
}
