use reqwest::Client;
use serde_json::{json, Value};
use anyhow::Result;
use crate::config::ChainConfig;
use crate::types::TokenHolding;

const STARKSCAN_GRAPHQL_URL: &str = "https://graphql-sepolia.starkscan.co/";

pub async fn fetch_tokens(
    client: &Client,
    chain_name: &str,
    chain_config: &ChainConfig,
) -> Result<Vec<TokenHolding>> {
    println!("🔍 Fetching tokens for {} from StarKScan", chain_name);
    
    let mut result = Vec::new();
    let wallet_address = &chain_config.wallet_address;
    
    // Fetch token balances using StarKScan GraphQL API
    match get_token_balances(client, wallet_address).await {
        Ok(tokens) => {
            for token in tokens {
                if let Some(token_holding) = parse_token_balance(&token, chain_config) {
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
        }
        Err(e) => {
            println!("❌ Failed to fetch tokens from StarKScan: {}", e);
            return Ok(Vec::new());
        }
    }
    
    println!("✅ {}: Found {} tokens", chain_name, result.len());
    Ok(result)
}

async fn get_token_balances(client: &Client, wallet_address: &str) -> Result<Vec<Value>> {
    let query = r#"
        query TokenBalancesByOwnerAddressTableQuery(
          $input: TokenBalancesByOwnerAddressInput!
        ) {
          tokenBalancesByOwnerAddress(input: $input) {
            id
            token_contract_address
            contract_token_identifier
            contract_token_contract {
              symbol
              is_social_verified
              icon_url
              id
            }
            balance_display
          }
        }
    "#;
    
    let variables = json!({
        "input": {
            "owner_address": wallet_address
        }
    });
    
    let payload = json!({
        "query": query,
        "variables": variables
    });
    
    let response = client
        .post(STARKSCAN_GRAPHQL_URL)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .header("Origin", "https://sepolia.starkscan.co")
        .header("Referer", "https://sepolia.starkscan.co/")
        .header("User-Agent", "Mozilla/5.0 (Linux; Android 13; SM-G981B) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Mobile Safari/537.36")
        .header("Sec-GPC", "1")
        .json(&payload)
        .send()
        .await?;
    
    if !response.status().is_success() {
        return Err(anyhow::anyhow!("HTTP error: {}", response.status()));
    }
    
    let json: Value = response.json().await?;
    
    if let Some(errors) = json.get("errors") {
        return Err(anyhow::anyhow!("GraphQL errors: {}", errors));
    }
    
    let token_balances = json
        .get("data")
        .and_then(|data| data.get("tokenBalancesByOwnerAddress"))
        .and_then(|balances| balances.as_array())
        .ok_or_else(|| anyhow::anyhow!("Invalid response structure"))?;
    
    Ok(token_balances.clone())
}

fn parse_token_balance(token_balance: &Value, chain_config: &ChainConfig) -> Option<TokenHolding> {
    let token_contract_address = token_balance
        .get("token_contract_address")?
        .as_str()?
        .to_string();
    
    let balance_display = token_balance
        .get("balance_display")?
        .as_str()?
        .to_string();
    
    let contract_token_contract = token_balance.get("contract_token_contract")?;
    
    let token_symbol = contract_token_contract
        .get("symbol")?
        .as_str()?
        .to_string();
    
    // Use symbol as name for now, or create a more descriptive name
    let token_name = match token_symbol.as_str() {
        "ETH" => "Ethereum".to_string(),
        "STRK" => "Starknet Token".to_string(),
        "WBTC" => "Wrapped Bitcoin".to_string(),
        "USDC" => "USD Coin".to_string(),
        "USDT" => "Tether USD".to_string(),
        _ => format!("{} Token", token_symbol),
    };
    
    // Get image URL from StarKScan or check config overrides
    let image_url = if let Some(custom_image) = chain_config.token_images.get(&token_contract_address) {
        // First priority: custom token image from config
        Some(custom_image.clone())
    } else if let Some(starkscan_image) = contract_token_contract
        .get("icon_url")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty()) {
        // Second priority: image from StarKScan
        Some(starkscan_image.to_string())
    } else {
        // Third priority: fallback image
        Some(chain_config.fallback_image_url.clone())
    };
    
    // Determine decimals based on token type
    let decimals = match token_symbol.as_str() {
        "ETH" => 18,
        "STRK" => 18,
        "WBTC" => 8,
        "USDC" | "USDT" => 6,
        _ => 18, // Default to 18 decimals for unknown tokens
    };
    
    // Determine if it's verified
    let is_verified = contract_token_contract
        .get("is_social_verified")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    
    let token_type = if is_verified {
        "Verified Token".to_string()
    } else {
        "Unverified Token".to_string()
    };
    
    Some(TokenHolding {
        token_name,
        token_symbol,
        token_address: Some(token_contract_address),
        balance: balance_display,
        decimals,
        network: "starknet-sepolia".to_string(),
        image_url,
        token_type,
    })
}
