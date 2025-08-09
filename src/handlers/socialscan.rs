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
    
    let mut result = Vec::new();
    let wallet_address = &chain_config.wallet_address;
    
    // Fetch tokens using SocialScan API
    let tokens_url = format!(
        "{}/explorer/address/{}/token_holdings",
        chain_config.base_url,
        wallet_address.to_lowercase()
    );
    
    match client.get(&tokens_url).send().await {
        Ok(response) => {
            if response.status().is_success() {
                match response.json::<Value>().await {
                    Ok(json) => {
                        // SocialScan API might return different structure, let's handle both cases
                        let items = if let Some(data) = json.as_array() {
                            // Direct array response
                            data
                        } else if let Some(data) = json.get("data").and_then(|v| v.as_array()) {
                            // Nested in "data" field
                            data
                        } else if let Some(result_field) = json.get("result") {
                            // Check if result contains array or data field
                            if let Some(data) = result_field.as_array() {
                                data
                            } else if let Some(data) = result_field.get("data").and_then(|v| v.as_array()) {
                                data
                            } else {
                                println!("❌ Unexpected JSON structure for {}: {:?}", chain_name, json);
                                return Ok(Vec::new());
                            }
                        } else {
                            println!("❌ Unexpected JSON structure for {}: {:?}", chain_name, json);
                            return Ok(Vec::new());
                        };

                        for item in items {
                            if let Ok(token_holding) = parse_token_item(item, chain_config) {
                                let is_blacklisted = token_holding
                                    .token_address
                                    .as_ref()
                                    .map(|addr| chain_config.blacklisted_tokens.iter().any(|b| b.eq_ignore_ascii_case(addr)))
                                    .unwrap_or(false)
                                    || chain_config.blacklisted_tokens.iter().any(|b| b.eq_ignore_ascii_case(&token_holding.token_symbol));
                                if !is_blacklisted {
                                    result.push(token_holding);
                                }
                            }
                        }
                        println!("✅ {}: Found {} tokens", chain_name, result.len());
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
    
    Ok(result)
}

fn parse_token_item(item: &Value, chain_config: &ChainConfig) -> Result<TokenHolding> {
    let balance = item["display_value"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Missing balance"))?
        .parse::<f64>()?;

    let token_symbol = item["token_symbol"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Missing token_symbol"))?
        .to_string();

    let token_name = item["token_name"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Missing token_name"))?
        .to_string();

    let token_address = item["token_address"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Missing token_address"))?
        .to_string();

    let decimals = item["token_info"]["decimals"]
        .as_u64()
        .unwrap_or(18) as u32;

    // Check for custom token image in config
    let image_url = chain_config.token_images
        .get(&token_address)
        .cloned()
        .or_else(|| Some(chain_config.fallback_image_url.clone()));

    Ok(TokenHolding {
        token_name,
        token_symbol,
        token_address: Some(token_address),
        balance: balance.to_string(),
        decimals,
        network: "monad-testnet".to_string(),
        image_url,
        token_type: "ERC20".to_string(),
    })
}
