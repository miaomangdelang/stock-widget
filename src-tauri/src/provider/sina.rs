use async_trait::async_trait;
use encoding_rs::GBK;
use reqwest::Client;

use crate::error::AppError;
use crate::models::{Instrument, Market, Quote, QuoteStatus};

use super::QuoteProvider;

const BASE: &str = "https://hq.sinajs.cn/list=";

pub struct SinaProvider {
    client: Client,
}

impl SinaProvider {
    pub fn new() -> Self {
        Self {
            client: Client::builder()
                .timeout(std::time::Duration::from_secs(8))
                .build()
                .expect("failed to build reqwest client"),
        }
    }

    fn parse_line(line: &str, inst: &Instrument) -> Option<Quote> {
        // var hq_str_sh600519="贵州茅台,1700.000,1695.000,...";
        let payload = line.splitn(2, '=').nth(1)?;
        let payload = payload.trim().trim_end_matches(';');
        let payload = payload.trim_start_matches('"').trim_end_matches('"');
        let parts: Vec<&str> = payload.split(',').collect();
        if parts.len() < 30 {
            return None;
        }
        let name = parts.get(0)?.to_string();
        let _open: f64 = parts.get(1)?.parse().ok()?;
        let prev_close: f64 = parts.get(2)?.parse().ok()?;
        let price_text = parts.get(3)?.trim().to_string();
        let price: f64 = price_text.parse().ok()?;
        let date = parts.get(30).cloned().unwrap_or_default();
        let time = parts.get(31).cloned().unwrap_or_default();
        let quote_time = if !date.is_empty() {
            Some(format!("{} {}", date, time))
        } else {
            None
        };
        let change = price - prev_close;
        let change_pct = if prev_close != 0.0 {
            change / prev_close * 100.0
        } else {
            0.0
        };

        let currency = match inst.market {
            Market::SH | Market::SZ => Some("CNY".into()),
            Market::HK => Some("HKD".into()),
            Market::US => Some("USD".into()),
        };

        Some(Quote {
            market: inst.market,
            symbol: inst.symbol.clone(),
            name: if name.is_empty() { None } else { Some(name) },
            price: Some(price),
            price_text: Some(price_text),
            change: Some(change),
            change_pct: Some(change_pct),
            prev_close: Some(prev_close),
            currency,
            quote_time,
            fetched_at: chrono::Local::now().to_rfc3339(),
            source: "sina".into(),
            status: QuoteStatus::Fresh,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_source_price_precision() {
        let mut fields = vec![""; 32];
        fields[0] = "标普500ETF";
        fields[1] = "580.000";
        fields[2] = "579.900";
        fields[3] = "580.123";
        fields[30] = "2026-08-31";
        fields[31] = "10:00:00";
        let line = format!("var hq_str_gb_spy=\"{}\";", fields.join(","));
        let instrument = Instrument {
            market: Market::US,
            symbol: "SPY".into(),
            display_name: None,
        };

        let quote = SinaProvider::parse_line(&line, &instrument).expect("quote parses");

        assert_eq!(quote.price, Some(580.123));
        assert_eq!(quote.price_text.as_deref(), Some("580.123"));
    }
}

impl Default for SinaProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl QuoteProvider for SinaProvider {
    fn id(&self) -> &'static str {
        "sina"
    }
    fn label(&self) -> &'static str {
        "新浪财经"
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
            Market::US => format!("gb_{}", s.to_ascii_lowercase()),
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
                .map(|i| Quote::error(i, "sina", QuoteStatus::Unsupported))
                .collect());
        }
        let url = format!("{}{}", BASE, codes.join(","));
        let resp = self
            .client
            .get(&url)
            .header("Referer", "https://finance.sina.com.cn")
            .send()
            .await?;
        let bytes = resp.bytes().await?;
        let (text, _, _) = GBK.decode(&bytes);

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
            if !line.starts_with("var hq_str_") {
                continue;
            }
            let code = line
                .strip_prefix("var hq_str_")
                .and_then(|s| s.split('=').next())
                .unwrap_or("")
                .to_string();
            if let Some(inst) = instruments_by_code.get(&code) {
                if let Some(q) = Self::parse_line(line, inst) {
                    by_key.insert(inst.key(), q);
                }
            }
        }
        let mut out = Vec::with_capacity(instruments.len());
        for inst in instruments {
            if !self.supports(inst.market) {
                out.push(Quote::error(inst, "sina", QuoteStatus::Unsupported));
                continue;
            }
            if let Some(q) = by_key.get(&inst.key()) {
                out.push(q.clone());
            } else {
                out.push(Quote::error(inst, "sina", QuoteStatus::Error));
            }
        }
        Ok(out)
    }
}
