use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Market {
    SH,
    SZ,
    HK,
    US,
}

impl Market {
    pub fn as_str(&self) -> &'static str {
        match self {
            Market::SH => "SH",
            Market::SZ => "SZ",
            Market::HK => "HK",
            Market::US => "US",
        }
    }
    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_ascii_uppercase().as_str() {
            "SH" => Some(Market::SH),
            "SZ" => Some(Market::SZ),
            "HK" => Some(Market::HK),
            "US" => Some(Market::US),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Instrument {
    pub market: Market,
    pub symbol: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
}

impl Instrument {
    pub fn key(&self) -> String {
        format!("{}:{}", self.market.as_str(), self.symbol)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuoteStatus {
    Fresh,
    Stale,
    Closed,
    Loading,
    Unsupported,
    InvalidSymbol,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Quote {
    pub market: Market,
    pub symbol: String,
    pub name: Option<String>,
    pub price: Option<f64>,
    /// 行情源返回的原始价格文本，用于保留源数据的小数精度。
    #[serde(default)]
    pub price_text: Option<String>,
    pub change: Option<f64>,
    pub change_pct: Option<f64>,
    pub prev_close: Option<f64>,
    pub currency: Option<String>,
    pub quote_time: Option<String>,
    pub fetched_at: String,
    pub source: String,
    pub status: QuoteStatus,
}

impl Quote {
    pub fn error(inst: &Instrument, source: &str, status: QuoteStatus) -> Self {
        Self {
            market: inst.market,
            symbol: inst.symbol.clone(),
            name: inst.display_name.clone(),
            price: None,
            price_text: None,
            change: None,
            change_pct: None,
            prev_close: None,
            currency: None,
            quote_time: None,
            fetched_at: chrono::Local::now().to_rfc3339(),
            source: source.to_string(),
            status,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchItem {
    pub id: i64,
    pub market: String,
    pub symbol: String,
    pub display_name: Option<String>,
    pub sort_order: i64,
    pub enabled: i64,
}
