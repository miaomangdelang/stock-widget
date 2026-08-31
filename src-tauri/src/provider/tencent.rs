use async_trait::async_trait;
use encoding_rs::GBK;
use reqwest::Client;

use crate::error::AppError;
use crate::models::{Instrument, Market, Quote, QuoteStatus};

use super::QuoteProvider;

const BASE: &str = "https://qt.gtimg.cn/q=";

pub struct TencentProvider {
    client: Client,
}

impl TencentProvider {
    pub fn new() -> Self {
        Self {
            client: Client::builder()
                .timeout(std::time::Duration::from_secs(8))
                .build()
                .expect("failed to build reqwest client"),
        }
    }

    fn parse_line(line: &str, inst: &Instrument) -> Option<Quote> {
        let payload = line.splitn(2, '=').nth(1)?;
        let payload = payload.trim().trim_end_matches(';');
        let payload = payload.trim_start_matches('"').trim_end_matches('"');
        let parts: Vec<&str> = payload.split('~').collect();
        if parts.len() < 40 {
            return None;
        }
        let name = parts.get(1)?.to_string();
        let symbol_code = parts.get(2)?.to_string();
        let price_text = parts.get(3)?.trim().to_string();
        let price: f64 = price_text.parse().ok()?;
        let prev_close: f64 = parts.get(4)?.parse().ok()?;
        let quote_time = parts.get(30).map(|s| s.to_string());
        let change: f64 = parts.get(31)?.parse().unwrap_or(0.0);
        let change_pct: f64 = parts.get(32)?.parse().unwrap_or(0.0);

        let currency = match inst.market {
            Market::SH | Market::SZ => Some("CNY".into()),
            Market::HK => Some("HKD".into()),
            Market::US => Some("USD".into()),
        };

        Some(Quote {
            market: inst.market,
            symbol: symbol_code.clone(),
            name: if name.is_empty() { None } else { Some(name) },
            price: Some(price),
            price_text: Some(price_text),
            change: Some(change),
            change_pct: Some(change_pct),
            prev_close: Some(prev_close),
            currency,
            quote_time,
            fetched_at: chrono::Local::now().to_rfc3339(),
            source: "tencent".into(),
            status: QuoteStatus::Fresh,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_source_price_precision() {
        let mut fields = vec![""; 40];
        fields[1] = "标普500ETF";
        fields[2] = "SPY";
        fields[3] = "580.123";
        fields[4] = "579.900";
        fields[30] = "20260831100000";
        fields[31] = "0.223";
        fields[32] = "0.0385";
        let line = format!("v_usSPY=\"{}\";", fields.join("~"));
        let instrument = Instrument {
            market: Market::US,
            symbol: "SPY".into(),
            display_name: None,
        };

        let quote = TencentProvider::parse_line(&line, &instrument).expect("quote parses");

        assert_eq!(quote.price, Some(580.123));
        assert_eq!(quote.price_text.as_deref(), Some("580.123"));
    }
}

impl Default for TencentProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl QuoteProvider for TencentProvider {
    fn id(&self) -> &'static str {
        "tencent"
    }
    fn label(&self) -> &'static str {
        "腾讯财经"
    }
    fn supported_markets(&self) -> Vec<Market> {
        vec![Market::SH, Market::SZ, Market::HK, Market::US]
    }
    fn build_code(&self, inst: &Instrument) -> Option<String> {
        let s = inst.symbol.trim();
        if s.is_empty() {
            return None;
        }
        Some(match inst.market {
            Market::SH => format!("sh{}", s.to_ascii_lowercase()),
            Market::SZ => format!("sz{}", s.to_ascii_lowercase()),
            Market::HK => format!("hk{}", s.to_ascii_lowercase()),
            Market::US => format!("us{}", s.to_ascii_uppercase()),
        })
    }
    async fn fetch_quotes(&self, instruments: &[Instrument]) -> Result<Vec<Quote>, AppError> {
        let mut codes: Vec<String> = Vec::new();
        for inst in instruments {
            if !self.supports(inst.market) {
                continue;
            }
            if let Some(code) = self.build_code(inst) {
                codes.push(code);
            }
        }
        if codes.is_empty() {
            return Ok(instruments
                .iter()
                .filter(|i| !self.supports(i.market))
                .map(|i| Quote::error(i, "tencent", QuoteStatus::Unsupported))
                .collect());
        }
        let url = format!("{}{}", BASE, codes.join(","));
        let resp = self.client.get(&url).send().await?;
        let bytes = resp.bytes().await?;
        let (text, _, _) = GBK.decode(&bytes);

        let mut by_code: std::collections::HashMap<String, Quote> = std::collections::HashMap::new();
        let mut by_key: std::collections::HashMap<String, Quote> = std::collections::HashMap::new();
        let mut instruments_by_code: std::collections::HashMap<String, &Instrument> =
            std::collections::HashMap::new();
        for inst in instruments {
            if let Some(code) = self.build_code(inst) {
                instruments_by_code.insert(code.clone(), inst);
            }
        }
        for line in text.lines() {
            let line = line.trim();
            if !line.starts_with("v_") {
                continue;
            }
            let code = line
                .trim_start_matches("v_")
                .split('=')
                .next()
                .unwrap_or("")
                .to_string();
            if let Some(inst) = instruments_by_code.get(&code) {
                if let Some(q) = Self::parse_line(line, inst) {
                    by_key.insert(inst.key(), q.clone());
                    by_code.insert(code.clone(), q);
                }
            }
        }
        let mut out = Vec::with_capacity(instruments.len());
        for inst in instruments {
            if !self.supports(inst.market) {
                out.push(Quote::error(inst, "tencent", QuoteStatus::Unsupported));
                continue;
            }
            if let Some(q) = by_key.get(&inst.key()) {
                out.push(q.clone());
            } else {
                out.push(Quote::error(inst, "tencent", QuoteStatus::Error));
            }
        }
        Ok(out)
    }
}
