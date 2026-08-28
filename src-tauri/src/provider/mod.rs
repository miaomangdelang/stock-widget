use async_trait::async_trait;

use crate::error::AppError;
use crate::models::{Instrument, Market, Quote};

pub mod sina;
pub mod tencent;

#[async_trait]
pub trait QuoteProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn label(&self) -> &'static str;
    fn supported_markets(&self) -> Vec<Market>;
    fn supports(&self, market: Market) -> bool {
        self.supported_markets().contains(&market)
    }
    fn build_code(&self, inst: &Instrument) -> Option<String>;
    async fn fetch_quotes(&self, instruments: &[Instrument]) -> Result<Vec<Quote>, AppError>;
}
