use serde::{Deserialize, Serialize};
use anyhow::Result;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub network: NetworkConfig,
    #[serde(flatten)]
    pub chains: HashMap<String, ChainConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkConfig {
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChainConfig {
    pub handler: String,
    pub base_url: String,
    pub wallet_address: String,
    pub fallback_image_url: String,
    pub fallback_tokens: Vec<String>,
    pub return_native: bool,
    #[serde(default)]
    pub token_images: HashMap<String, String>,
    #[serde(default)]
    pub blacklisted_tokens: Vec<String>,
    #[serde(default)]
    pub chain_id: Option<String>,
    #[serde(default = "default_cache_true")]
    pub cache: bool,
    #[serde(default = "default_cache_ttl_secs")]
    pub cache_ttl_secs: u64,
}

impl Config {
    pub fn load() -> Result<Self> {
        let config_str = std::fs::read_to_string("config.toml")?;
        let config: Config = toml::from_str(&config_str)?;
        Ok(config)
    }

 pub fn get_all_chains(&self) -> HashMap<String, ChainConfig> {
    self.chains.clone()
}
}

fn default_cache_true() -> bool { true }
fn default_cache_ttl_secs() -> u64 { 60 }
