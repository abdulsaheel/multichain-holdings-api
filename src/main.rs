mod config;
mod handlers;
mod types;

use config::Config;
use handlers::{blockscout, socialscan, solana, starkscan, sui};
use types::TokenHolding;
use reqwest::Client;
use warp::Filter;
use anyhow::Result;
use std::collections::HashMap;

#[tokio::main]
async fn main() -> Result<()> {
    // Load configuration
    let config = Config::load()?;
    let client = Client::new();
    
    println!("🚀 Multi-Chain Faucet Info Server starting...");
    println!("� Monitoring chains:");
    
    let chains = config.get_all_chains();
    for (chain_name, chain_config) in &chains {
        println!("  📍 {}: {} ({})", chain_name, chain_config.wallet_address, chain_config.base_url);
    }
    
    // CORS configuration
    let cors = warp::cors()
        .allow_any_origin()
        .allow_headers(vec!["content-type"])
             .allow_methods(vec!["GET"]);
    
    // Clone for use in routes
    let config_for_route = config.clone();
    let client_for_route = client.clone();
    
    // Health check endpoint
    let health = warp::path("health")
        .and(warp::get())
        .map(|| {
             warp::reply::json(&serde_json::json!({
                "status": "healthy",
                "service": "multi-chain-faucet-info-server",
                 "supported_chains": ["ethereum_sepolia", "arbitrum_sepolia", "base_sepolia", "optimism_sepolia", "unichain_sepolia", "monad_testnet", "solana_devnet", "starknet_sepolia", "sui_testnet"]
            }))
        });
    
    // All chains tokens endpoint
    let all_tokens = warp::path("tokens")
        .and(warp::get())
        .and(warp::any().map(move || client_for_route.clone()))
        .and(warp::any().map(move || config_for_route.clone()))
        .and_then(get_all_tokens);
    
    // Individual chain endpoints
    let chain_client = client.clone();
    let chain_config = config.clone();
    let ethereum_sepolia = warp::path!("ethereum-sepolia" / "tokens")
        .and(warp::get())
        .and(warp::any().map(move || chain_client.clone()))
        .and(warp::any().map(move || chain_config.clone()))
        .and_then(|client, config| get_chain_tokens(client, config, "ethereum_sepolia"));
    
    let chain_client = client.clone();
    let chain_config = config.clone();
    let arbitrum_sepolia = warp::path!("arbitrum-sepolia" / "tokens")
        .and(warp::get())
        .and(warp::any().map(move || chain_client.clone()))
        .and(warp::any().map(move || chain_config.clone()))
        .and_then(|client, config| get_chain_tokens(client, config, "arbitrum_sepolia"));
    
    let chain_client = client.clone();
    let chain_config = config.clone();
    let base_sepolia = warp::path!("base-sepolia" / "tokens")
        .and(warp::get())
        .and(warp::any().map(move || chain_client.clone()))
        .and(warp::any().map(move || chain_config.clone()))
        .and_then(|client, config| get_chain_tokens(client, config, "base_sepolia"));
    
    let chain_client = client.clone();
    let chain_config = config.clone();
    let optimism_sepolia = warp::path!("optimism-sepolia" / "tokens")
        .and(warp::get())
        .and(warp::any().map(move || chain_client.clone()))
        .and(warp::any().map(move || chain_config.clone()))
        .and_then(|client, config| get_chain_tokens(client, config, "optimism_sepolia"));
    
    let chain_client = client.clone();
    let chain_config = config.clone();
    let unichain_sepolia = warp::path!("unichain-sepolia" / "tokens")
        .and(warp::get())
        .and(warp::any().map(move || chain_client.clone()))
        .and(warp::any().map(move || chain_config.clone()))
        .and_then(|client, config| get_chain_tokens(client, config, "unichain_sepolia"));
    
    let chain_client = client.clone();
    let chain_config = config.clone();
    let monad_testnet = warp::path!("monad-testnet" / "tokens")
        .and(warp::get())
        .and(warp::any().map(move || chain_client.clone()))
        .and(warp::any().map(move || chain_config.clone()))
        .and_then(|client, config| get_chain_tokens(client, config, "monad_testnet"));
    
    let chain_client = client.clone();
    let chain_config = config.clone();
    let solana_devnet = warp::path!("solana-devnet" / "tokens")
        .and(warp::get())
        .and(warp::any().map(move || chain_client.clone()))
        .and(warp::any().map(move || chain_config.clone()))
        .and_then(|client, config| get_chain_tokens(client, config, "solana_devnet"));
    
    let chain_client = client.clone();
    let chain_config = config.clone();
    let starknet_sepolia = warp::path!("starknet-sepolia" / "tokens")
        .and(warp::get())
        .and(warp::any().map(move || chain_client.clone()))
        .and(warp::any().map(move || chain_config.clone()))
        .and_then(|client, config| get_chain_tokens(client, config, "starknet_sepolia"));
    
    let routes = health
        .or(all_tokens)
        .or(ethereum_sepolia)
        .or(arbitrum_sepolia)
        .or(base_sepolia)
        .or(optimism_sepolia)
        .or(unichain_sepolia)
        .or(monad_testnet)
        .or(solana_devnet)
         .or(starknet_sepolia)
         // SUI testnet
         .or(
            {
                let chain_client = client.clone();
                let chain_config = config.clone();
                warp::path!("sui-testnet" / "tokens")
                .and(warp::get())
                .and(warp::any().map(move || chain_client.clone()))
                .and(warp::any().map(move || chain_config.clone()))
                .and_then(|client, config| get_chain_tokens(client, config, "sui_testnet"))
            }
         )
        .with(cors);
    
    println!("📋 Available endpoints:");
    println!("  GET /health - Health check");
    println!("  GET /tokens - Get tokens from all supported chains");
    println!("  GET /ethereum-sepolia/tokens - Get Ethereum Sepolia tokens");
    println!("  GET /arbitrum-sepolia/tokens - Get Arbitrum Sepolia tokens");
    println!("  GET /base-sepolia/tokens - Get Base Sepolia tokens");
    println!("  GET /optimism-sepolia/tokens - Get Optimism Sepolia tokens");
    println!("  GET /unichain-sepolia/tokens - Get Unichain Sepolia tokens");
    println!("  GET /monad-testnet/tokens - Get Monad Testnet tokens");
    println!("  GET /solana-devnet/tokens - Get Solana Devnet tokens");
     println!("  GET /starknet-sepolia/tokens - Get StarkNet Sepolia tokens");
     println!("  GET /sui-testnet/tokens - Get Sui Testnet tokens");
    println!();
    println!("🌐 Server running on http://localhost:{}", config.network.port);
    
    let port = config.network.port;
    warp::serve(routes)
        .run(([127, 0, 0, 1], port))
        .await;
    
    Ok(())
}

async fn get_all_tokens(
    client: Client,
    config: Config,
) -> Result<impl warp::Reply, warp::Rejection> {
    let mut all_holdings: HashMap<String, Vec<TokenHolding>> = HashMap::new();
    let chains = config.get_all_chains();
    
    for (chain_name, chain_config) in &chains {
        if chain_config.handler == "blockscout" {
            match blockscout::fetch_tokens(&client, &chain_name, chain_config).await {
                Ok(tokens) => {
                    all_holdings.insert(chain_name.clone(), tokens);
                }
                Err(e) => {
                    eprintln!("❌ Error fetching {} tokens: {}", chain_name, e);
                    all_holdings.insert(chain_name.clone(), Vec::new());
                }
            }
        } else if chain_config.handler == "socialscan" {
            match socialscan::fetch_tokens(&client, &chain_name, chain_config).await {
                Ok(tokens) => {
                    all_holdings.insert(chain_name.clone(), tokens);
                }
                Err(e) => {
                    eprintln!("❌ Error fetching {} tokens: {}", chain_name, e);
                    all_holdings.insert(chain_name.clone(), Vec::new());
                }
            }
        } else if chain_config.handler == "solana" {
            match solana::fetch_tokens(&client, &chain_name, chain_config).await {
                Ok(tokens) => {
                    all_holdings.insert(chain_name.clone(), tokens);
                }
                Err(e) => {
                    eprintln!("❌ Error fetching {} tokens: {}", chain_name, e);
                    all_holdings.insert(chain_name.clone(), Vec::new());
                }
            }
        } else if chain_config.handler == "starkscan" {
            match starkscan::fetch_tokens(&client, &chain_name, chain_config).await {
                Ok(tokens) => {
                    all_holdings.insert(chain_name.clone(), tokens);
                }
                Err(e) => {
                    eprintln!("❌ Error fetching {} tokens: {}", chain_name, e);
                    all_holdings.insert(chain_name.clone(), Vec::new());
                }
            }
        } else if chain_config.handler == "sui" {
            match sui::fetch_tokens(&client, &chain_name, chain_config).await {
                Ok(tokens) => {
                    all_holdings.insert(chain_name.clone(), tokens);
                }
                Err(e) => {
                    eprintln!("❌ Error fetching {} tokens: {}", chain_name, e);
                    all_holdings.insert(chain_name.clone(), Vec::new());
                }
            }
        }
    }
    
    let total_tokens: usize = all_holdings.values().map(|tokens: &Vec<_>| tokens.len()).sum();
    
    Ok(warp::reply::json(&serde_json::json!({
        "chains": all_holdings,
        "total_chains": all_holdings.len(),
        "total_tokens": total_tokens,
        "timestamp": chrono::Utc::now().to_rfc3339()
    })))
}

async fn get_chain_tokens(
    client: Client,
    config: Config,
    chain_name: &'static str,
) -> Result<impl warp::Reply, warp::Rejection> {
    let chains = config.get_all_chains();
    
    if let Some(chain_config) = chains.get(chain_name) {
        if chain_config.handler == "blockscout" {
            match blockscout::fetch_tokens(&client, chain_name, chain_config).await {
                Ok(tokens) => {
                    return Ok(warp::reply::json(&serde_json::json!({
                        "chain": chain_name,
                        "wallet_address": chain_config.wallet_address,
                        "tokens": tokens,
                        "total_tokens": tokens.len(),
                        "timestamp": chrono::Utc::now().to_rfc3339()
                    })));
                }
                Err(e) => {
                    eprintln!("❌ Error fetching {} tokens: {}", chain_name, e);
                    return Ok(warp::reply::json(&serde_json::json!({
                        "error": "Failed to fetch tokens",
                        "chain": chain_name,
                        "message": e.to_string()
                    })));
                }
            }
        } else if chain_config.handler == "socialscan" {
            match socialscan::fetch_tokens(&client, chain_name, chain_config).await {
                Ok(tokens) => {
                    return Ok(warp::reply::json(&serde_json::json!({
                        "chain": chain_name,
                        "wallet_address": chain_config.wallet_address,
                        "tokens": tokens,
                        "total_tokens": tokens.len(),
                        "timestamp": chrono::Utc::now().to_rfc3339()
                    })));
                }
                Err(e) => {
                    eprintln!("❌ Error fetching {} tokens: {}", chain_name, e);
                    return Ok(warp::reply::json(&serde_json::json!({
                        "error": "Failed to fetch tokens",
                        "chain": chain_name,
                        "message": e.to_string()
                    })));
                }
            }
        } else if chain_config.handler == "solana" {
            match solana::fetch_tokens(&client, chain_name, chain_config).await {
                Ok(tokens) => {
                    return Ok(warp::reply::json(&serde_json::json!({
                        "chain": chain_name,
                        "wallet_address": chain_config.wallet_address,
                        "tokens": tokens,
                        "total_tokens": tokens.len(),
                        "timestamp": chrono::Utc::now().to_rfc3339()
                    })));
                }
                Err(e) => {
                    eprintln!("❌ Error fetching {} tokens: {}", chain_name, e);
                    return Ok(warp::reply::json(&serde_json::json!({
                        "error": "Failed to fetch tokens",
                        "chain": chain_name,
                        "message": e.to_string()
                    })));
                }
            }
        } else if chain_config.handler == "starkscan" {
            match starkscan::fetch_tokens(&client, chain_name, chain_config).await {
                Ok(tokens) => {
                    return Ok(warp::reply::json(&serde_json::json!({
                        "chain": chain_name,
                        "wallet_address": chain_config.wallet_address,
                        "tokens": tokens,
                        "total_tokens": tokens.len(),
                        "timestamp": chrono::Utc::now().to_rfc3339()
                    })));
                }
                Err(e) => {
                    eprintln!("❌ Error fetching {} tokens: {}", chain_name, e);
                    return Ok(warp::reply::json(&serde_json::json!({
                        "error": "Failed to fetch tokens",
                        "chain": chain_name,
                        "message": e.to_string()
                    })));
                }
            }
        } else if chain_config.handler == "sui" {
            match sui::fetch_tokens(&client, chain_name, chain_config).await {
                Ok(tokens) => {
                    return Ok(warp::reply::json(&serde_json::json!({
                        "chain": chain_name,
                        "wallet_address": chain_config.wallet_address,
                        "tokens": tokens,
                        "total_tokens": tokens.len(),
                        "timestamp": chrono::Utc::now().to_rfc3339()
                    })));
                }
                Err(e) => {
                    eprintln!("❌ Error fetching {} tokens: {}", chain_name, e);
                    return Ok(warp::reply::json(&serde_json::json!({
                        "error": "Failed to fetch tokens",
                        "chain": chain_name,
                        "message": e.to_string()
                    })));
                }
            }
        }
    }
    
    Ok(warp::reply::json(&serde_json::json!({
        "error": "Chain not found or not supported",
        "chain": chain_name
    })))
}
