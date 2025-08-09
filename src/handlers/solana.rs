use reqwest::Client;
use serde_json::{json, Value};
use anyhow::Result;
use crate::config::ChainConfig;
use crate::types::TokenHolding;
use std::collections::HashMap;
use futures::future;

const SOLANA_DEVNET_RPC: &str = "https://api.devnet.solana.com";
const TOKEN_PROGRAM_ID: &str = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
const TOKEN_2022_PROGRAM_ID: &str = "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb";

pub async fn fetch_tokens(
    client: &Client,
    chain_name: &str,
    chain_config: &ChainConfig,
) -> Result<Vec<TokenHolding>> {
    println!("🔍 Fetching tokens for {} from Solana Devnet", chain_name);
    
    let mut result = Vec::new();
    let wallet_address = &chain_config.wallet_address;
    
    // Fire requests concurrently
    let fut_native = async {
        if chain_config.return_native {
            if let Ok(sol_balance) = get_sol_balance(client, wallet_address).await {
                let is_blacklisted = chain_config
                    .blacklisted_tokens
                    .iter()
                    .any(|b| b.eq_ignore_ascii_case("SOL") || b.eq_ignore_ascii_case("So11111111111111111111111111111111111111112"));
                if !is_blacklisted { Some(sol_balance) } else { None }
            } else { None }
        } else { None }
    };

    let fut_spl = async {
        match get_token_accounts(client, wallet_address, TOKEN_PROGRAM_ID, "SPL Token").await {
            Ok(mut spl_tokens) => {
                spl_tokens.retain(|t| {
                    let addr_match = t
                        .token_address
                        .as_ref()
                        .map(|addr| chain_config.blacklisted_tokens.iter().any(|b| b.eq_ignore_ascii_case(addr)))
                        .unwrap_or(false);
                    let sym_match = chain_config
                        .blacklisted_tokens
                        .iter()
                        .any(|b| b.eq_ignore_ascii_case(&t.token_symbol));
                    !(addr_match || sym_match)
                });
                spl_tokens
            }
            Err(_) => Vec::new(),
        }
    };

    let fut_2022 = async {
        match get_token_accounts(client, wallet_address, TOKEN_2022_PROGRAM_ID, "Token-2022").await {
            Ok(mut tokens) => {
                tokens.retain(|t| {
                    let addr_match = t
                        .token_address
                        .as_ref()
                        .map(|addr| chain_config.blacklisted_tokens.iter().any(|b| b.eq_ignore_ascii_case(addr)))
                        .unwrap_or(false);
                    let sym_match = chain_config
                        .blacklisted_tokens
                        .iter()
                        .any(|b| b.eq_ignore_ascii_case(&t.token_symbol));
                    !(addr_match || sym_match)
                });
                tokens
            }
            Err(_) => Vec::new(),
        }
    };

    let (native_opt, mut spl_tokens, mut t2022_tokens) = future::join3(fut_native, fut_spl, fut_2022).await;
    if let Some(native) = native_opt { result.push(native); }
    result.append(&mut spl_tokens);
    result.append(&mut t2022_tokens);
    
    println!("✅ {}: Found {} tokens", chain_name, result.len());
    Ok(result)
}

async fn get_sol_balance(client: &Client, wallet_address: &str) -> Result<TokenHolding> {
    let payload = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "getBalance",
        "params": [wallet_address]
    });
    
    let response = client
        .post(SOLANA_DEVNET_RPC)
        .json(&payload)
        .send()
        .await?;
    
    let json: Value = response.json().await?;
    
    if let Some(lamports) = json.get("result").and_then(|r| r.get("value")).and_then(|v| v.as_u64()) {
        let sol_balance = lamports as f64 / 1_000_000_000.0; // Convert lamports to SOL
        
        Ok(TokenHolding {
            token_name: "Solana".to_string(),
            token_symbol: "SOL".to_string(),
            token_address: None, // Native token has no contract address
            balance: format!("{:.9}", sol_balance),
            decimals: 9,
            network: "solana-devnet".to_string(),
            image_url: Some("https://raw.githubusercontent.com/solana-labs/token-list/main/assets/mainnet/So11111111111111111111111111111111111111112/logo.png".to_string()),
            token_type: "Native".to_string(),
        })
    } else {
        Err(anyhow::anyhow!("Failed to get SOL balance"))
    }
}

async fn get_token_accounts(
    client: &Client,
    wallet_address: &str,
    program_id: &str,
    token_standard: &str,
) -> Result<Vec<TokenHolding>> {
    let payload = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "getTokenAccountsByOwner",
        "params": [
            wallet_address,
            {"programId": program_id},
            {"encoding": "jsonParsed"}
        ]
    });
    
    let response = client
        .post(SOLANA_DEVNET_RPC)
        .json(&payload)
        .send()
        .await?;
    
    let json: Value = response.json().await?;
    
    let mut tokens = Vec::new();
    let mut metadata_cache: HashMap<String, TokenMetadata> = HashMap::new();
    
    if let Some(token_accounts) = json.get("result").and_then(|r| r.get("value")).and_then(|v| v.as_array()) {
        for token_account in token_accounts {
            if let Some(token_holding) = parse_token_account(client, token_account, token_standard, &mut metadata_cache).await {
                tokens.push(token_holding);
            }
        }
    }
    
    Ok(tokens)
}

#[derive(Clone)]
struct TokenMetadata {
    name: String,
    symbol: String,
    image_url: Option<String>,
}

async fn parse_token_account(
    client: &Client,
    token_account: &Value,
    token_standard: &str,
    metadata_cache: &mut HashMap<String, TokenMetadata>,
) -> Option<TokenHolding> {
    let account_data = token_account.get("account")?.get("data")?.get("parsed")?.get("info")?;
    
    let mint = account_data.get("mint")?.as_str()?.to_string();
    let token_amount = account_data.get("tokenAmount")?;
    let balance = token_amount.get("uiAmountString")?.as_str()?.to_string();
    let decimals = token_amount.get("decimals")?.as_u64()? as u32;
    
    // Try to get metadata from cache first, then fetch if not available
    let metadata = if let Some(cached) = metadata_cache.get(&mint) {
        cached.clone()
    } else {
        let fetched = fetch_token_metadata(client, &mint).await;
        metadata_cache.insert(mint.clone(), fetched.clone());
        fetched
    };
    
    Some(TokenHolding {
        token_name: metadata.name,
        token_symbol: metadata.symbol,
        token_address: Some(mint),
        balance,
        decimals,
        network: "solana-devnet".to_string(),
        image_url: metadata.image_url,
        token_type: token_standard.to_string(),
    })
}

async fn fetch_token_metadata(_client: &Client, mint: &str) -> TokenMetadata {
    // Simplified, reliable metadata: derive symbol and name from mint when unavailable.
    TokenMetadata {
        name: format!("Token {}", &mint[..std::cmp::min(8, mint.len())]),
        symbol: mint.chars().take(4).collect::<String>().to_uppercase(),
        image_url: Some("https://raw.githubusercontent.com/solana-labs/token-list/main/assets/mainnet/So11111111111111111111111111111111111111112/logo.png".to_string()),
    }
}
