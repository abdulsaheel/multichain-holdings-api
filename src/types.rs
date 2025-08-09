use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenHolding {
    pub token_name: String,
    pub token_symbol: String,
    pub token_address: Option<String>,
    pub balance: String,
    pub decimals: u32,
    pub network: String,
    pub image_url: Option<String>,
    pub token_type: String,
}
