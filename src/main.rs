mod config;
mod handlers;
mod types;

use config::Config;
use handlers::{blockscout, socialscan, solana, starkscan, sui, routescan, bitcoin};
use types::{TokenHolding, CacheEntry};
use reqwest::Client;
use warp::Filter;
use anyhow::Result;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use std::time::{Duration, Instant};
use serde::Deserialize;
use log::{info, warn, error};

#[tokio::main]
async fn main() -> Result<()> {
    // Init logging
    env_logger::init();
    // Load configuration
    let config = Config::load()?;
    // Tune reqwest client for better performance
    let client = reqwest::Client::builder()
        .pool_max_idle_per_host(8)
        .tcp_keepalive(std::time::Duration::from_secs(30))
        .build()?;
    
    info!("Multi-Chain Faucet Info Server starting...");
    info!("Monitoring chains:");
    
    let chains = config.get_all_chains();
    for (chain_name, chain_config) in &chains {
        info!("  - {} [{}]: {}", chain_name, chain_config.handler, chain_config.wallet_address);
    }
    
    // CORS configuration
    let cors = warp::cors()
        .allow_any_origin()
        .allow_headers(vec!["content-type"])
             .allow_methods(vec!["GET"]);
    
    // Shared in-memory cache: chain_name -> CacheEntry
    let cache: Arc<RwLock<HashMap<String, CacheEntry>>> = Arc::new(RwLock::new(HashMap::new()));

    // Background refresher
    spawn_background_refresher(client.clone(), config.clone(), cache.clone());
    // Initial warm-up fetch (non-blocking per chain)
    warmup_cache(client.clone(), config.clone(), cache.clone());

    // Clone for use in routes
    let config_for_route = config.clone();
    let client_for_route = client.clone();
    let cache_for_route = cache.clone();
    
    // Health check endpoint (dynamic supported chains)
    let health_config = config.clone();
    let health = warp::path("health")
        .and(warp::get())
        .and(warp::any().map(move || health_config.clone()))
        .map(|cfg: Config| {
            let chains_map = cfg.get_all_chains();
            let mut supported: Vec<String> = chains_map.keys().cloned().collect();
            supported.sort();
            warp::reply::json(&serde_json::json!({
                "status": "healthy",
                "service": "multi-chain-faucet-info-server",
                "supported_chains": supported
            }))
        });
    
    // All chains tokens endpoint
    let all_tokens = warp::path("tokens")
        .and(warp::get())
        .and(warp::query::<TokensQueryParams>())
        .and(warp::any().map(move || client_for_route.clone()))
        .and(warp::any().map(move || config_for_route.clone()))
        .and(warp::any().map(move || cache_for_route.clone()))
        .and_then(get_all_tokens);
    
    // Dynamic chain endpoint: /{chain}/tokens
    let chain_client = client.clone();
    let chain_config = config.clone();
    let chain_tokens_route = warp::path!(String / "tokens")
        .and(warp::get())
        .and(warp::query::<TokensQueryParams>())
        .and(warp::any().map(move || chain_client.clone()))
        .and(warp::any().map(move || chain_config.clone()))
        .and(warp::any().map(move || cache.clone()))
        .and_then(|chain_slug: String, query, client, config, cache| get_chain_tokens(query, client, config, cache, chain_slug));
    
    let routes = health
        .or(all_tokens)
        .or(chain_tokens_route)
        .with(cors);
    
    info!("Available endpoints:");
    info!("  GET /health - Health check");
    info!("  GET /tokens - Get tokens from all supported chains");
    info!("  GET /{{chain}}/tokens - Get tokens for any configured chain (replace {{chain}} from /health)");
    info!("");
    info!("Server running on http://localhost:{}", config.network.port);
    
    let port = config.network.port;
    warp::serve(routes)
        .run(([127, 0, 0, 1], port))
        .await;
    
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
struct TokensQueryParams {
    address: Option<String>,
}

async fn get_all_tokens(
    query: TokensQueryParams,
    client: Client,
    config: Config,
    cache: Arc<RwLock<HashMap<String, CacheEntry>>>,
) -> Result<impl warp::Reply, warp::Rejection> {
    let mut all_holdings: HashMap<String, Vec<TokenHolding>> = HashMap::new();
    let chains = config.get_all_chains();

    if let Some(addr) = &query.address {
        // Live fetch for the provided address (bypasses cache)
        let fetches = chains.iter().map(|(chain_name, chain_config)| {
            let client = client.clone();
            let chain_name = chain_name.clone();
            let mut cc = chain_config.clone();
            cc.wallet_address = addr.clone();
            async move {
                match fetch_by_handler(&client, &chain_name, &cc).await {
                    Ok(tokens) => (chain_name, tokens),
                    Err(e) => {
                        warn!("Fetch error for {}: {}", chain_name, e);
                        (chain_name, Vec::new())
                    }
                }
            }
        });
        let results: Vec<(String, Vec<TokenHolding>)> = futures::future::join_all(fetches).await;
        for (name, tokens) in results { all_holdings.insert(name, tokens); }
    } else {
        // Return cached values only (no outbound calls)
        for (name, chain_cfg) in chains {
            if chain_cfg.cache {
                if let Some(entry) = { cache.read().await.get(&name).cloned() } {
                    all_holdings.insert(name, entry.tokens);
                    continue;
                }
            }
            all_holdings.insert(name, Vec::new());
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
    query: TokensQueryParams,
    client: Client,
    config: Config,
    cache: Arc<RwLock<HashMap<String, CacheEntry>>>,
    chain_name: String,
) -> Result<impl warp::Reply, warp::Rejection> {
    let chains = config.get_all_chains();
    
    if let Some(chain_config) = chains.get(&chain_name) {
        let original_wallet = chain_config.wallet_address.clone();
        let mut effective_config = chain_config.clone();
        let query_addr_opt = query.address.clone();
        if let Some(addr) = query_addr_opt.clone() {
            effective_config.wallet_address = addr;
        }
        // If no query address or it matches config wallet, try cache first
        let should_use_cache = query_addr_opt.as_ref().map(|a| a == &original_wallet).unwrap_or(true);
        if should_use_cache && effective_config.cache {
            if let Some(entry) = { cache.read().await.get(&chain_name).cloned() } {
                return Ok(warp::reply::json(&serde_json::json!({
                    "chain": chain_name,
                    "wallet_address": original_wallet,
                    "tokens": entry.tokens,
                    "total_tokens": entry.tokens.len(),
                    "timestamp": chrono::Utc::now().to_rfc3339()
                })));
            }
        }
        // Otherwise perform live fetch (for query address or as fallback when cache empty)
        match fetch_by_handler(&client, &chain_name, &effective_config).await {
            Ok(tokens) => {
                return Ok(warp::reply::json(&serde_json::json!({
                    "chain": chain_name,
                    "wallet_address": effective_config.wallet_address,
                    "tokens": tokens,
                    "total_tokens": tokens.len(),
                    "timestamp": chrono::Utc::now().to_rfc3339()
                })));
            }
            Err(e) => {
                error!("Live fetch error for {}: {}", chain_name, e);
                return Ok(warp::reply::json(&serde_json::json!({
                    "error": "Failed to fetch tokens",
                    "chain": chain_name,
                    "message": e.to_string()
                })));
            }
        }
    }
    
    let mut available: Vec<String> = chains.keys().cloned().collect();
    available.sort();
    Ok(warp::reply::json(&serde_json::json!({
        "error": "Chain not found or not supported",
        "chain": chain_name,
        "available_chains": available
    })))
}
fn spawn_background_refresher(client: Client, config: Config, cache: Arc<RwLock<HashMap<String, CacheEntry>>>) {
    tokio::spawn(async move {
        loop {
            let chains = config.get_all_chains();
            // For each chain, schedule a refresh only when expired based on its TTL
            for (chain_name, chain_cfg) in chains {
                if !chain_cfg.cache { continue; }
                let maybe_entry = { cache.read().await.get(&chain_name).cloned() };
                let expired = match maybe_entry {
                    Some(entry) => entry.fetched_at.elapsed().as_secs() >= entry.ttl_secs,
                    None => true,
                };
                if expired {
                    let client = client.clone();
                    let chain_name_cloned = chain_name.clone();
                    let cache = cache.clone();
                    tokio::spawn(async move {
                        if let Ok(tokens) = fetch_by_handler(&client, &chain_name_cloned, &chain_cfg).await {
                            let entry = CacheEntry { tokens, fetched_at: Instant::now(), ttl_secs: chain_cfg.cache_ttl_secs };
                            cache.write().await.insert(chain_name_cloned, entry);
                        }
                    });
                }
            }
            // Sleep a small tick and re-check expirations, TTL governs actual refresh time
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    });
}

async fn fetch_by_handler(client: &Client, chain_name: &str, chain_config: &config::ChainConfig) -> Result<Vec<TokenHolding>, anyhow::Error> {
    if chain_config.handler == "blockscout" {
        blockscout::fetch_tokens(client, chain_name, chain_config).await
    } else if chain_config.handler == "socialscan" {
        socialscan::fetch_tokens(client, chain_name, chain_config).await
    } else if chain_config.handler == "solana" {
        solana::fetch_tokens(client, chain_name, chain_config).await
    } else if chain_config.handler == "starkscan" {
        starkscan::fetch_tokens(client, chain_name, chain_config).await
    } else if chain_config.handler == "sui" {
        sui::fetch_tokens(client, chain_name, chain_config).await
    } else if chain_config.handler == "routescan" {
        routescan::fetch_tokens(client, chain_name, chain_config).await
    } else if chain_config.handler == "bitcoin" {
        bitcoin::fetch_tokens(client, chain_name, chain_config).await
    } else {
        Ok(Vec::new())
    }
}

fn warmup_cache(client: Client, config: Config, cache: Arc<RwLock<HashMap<String, CacheEntry>>>) {
    tokio::spawn(async move {
        let chains = config.get_all_chains();
        for (chain_name, chain_cfg) in chains {
            if !chain_cfg.cache { continue; }
            let client = client.clone();
            let cache = cache.clone();
            tokio::spawn(async move {
                if let Ok(tokens) = fetch_by_handler(&client, &chain_name, &chain_cfg).await {
                    let entry = CacheEntry { tokens, fetched_at: Instant::now(), ttl_secs: chain_cfg.cache_ttl_secs };
                    cache.write().await.insert(chain_name, entry);
                }
            });
        }
    });
}
