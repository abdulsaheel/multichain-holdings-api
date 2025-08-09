use serde::{Deserialize, Serialize};
use anyhow::Result;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub network: NetworkConfig,
    pub ethereum_sepolia: ChainConfig,
    pub arbitrum_sepolia: ChainConfig,
    pub base_sepolia: ChainConfig,
    pub optimism_sepolia: ChainConfig,
    pub unichain_sepolia: ChainConfig,
    pub monad_testnet: ChainConfig,
    pub solana_devnet: ChainConfig,
    pub starknet_sepolia: ChainConfig,
    pub sui_testnet: ChainConfig,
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
}

impl Config {
    pub fn load() -> Result<Self> {
        let config_str = std::fs::read_to_string("config.toml")?;
        let config: Config = toml::from_str(&config_str)?;
        Ok(config)
    }

 pub fn get_all_chains(&self) -> HashMap<String, ChainConfig> {
    let mut chains = HashMap::new();
    chains.insert("ethereum_sepolia".to_string(), self.ethereum_sepolia.clone());
    chains.insert("arbitrum_sepolia".to_string(), self.arbitrum_sepolia.clone());
    chains.insert("base_sepolia".to_string(), self.base_sepolia.clone());
    chains.insert("optimism_sepolia".to_string(), self.optimism_sepolia.clone());
    chains.insert("unichain_sepolia".to_string(), self.unichain_sepolia.clone());
    chains.insert("monad_testnet".to_string(), self.monad_testnet.clone());
    chains.insert("solana_devnet".to_string(), self.solana_devnet.clone());
    chains.insert("starknet_sepolia".to_string(), self.starknet_sepolia.clone());
        chains.insert("sui_testnet".to_string(), self.sui_testnet.clone());
    chains
}
}
