use anyhow::Result;
use chrono::{DateTime, Utc};
use polymarket_client_sdk::{
    gamma::types::response::Market as GammaMarket,
    types::{Decimal, U256},
};

use crate::polymarket::get_current_btc_5min_market;

#[derive(Debug, Clone)]
pub struct ActiveMarket {
    pub question_id: String,
    pub condition_id: String,
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
    pub up_token_id: U256,
    pub down_token_id: U256,
    pub up_price: Decimal,
    pub down_price: Decimal,
}

impl ActiveMarket {
    pub fn secs_to_close(&self) -> u64 {
        let now = Utc::now();
        if self.end_time <= now {
            return 0;
        }
        (self.end_time - now).num_seconds().max(0) as u64
    }

    pub fn phase(&self) -> &'static str {
        match self.secs_to_close() {
            s if s > 240 => "PHASE 1 — ENTRY WINDOW",
            s if s > 90 => "PHASE 2 — MONITOR",
            _ => "PHASE 3 — GAMMA / AVOID",
        }
    }

    pub fn is_expired(&self) -> bool {
        self.secs_to_close() == 0
    }
}

// Parse ActiveMarket from native GammaMarket
fn try_parse(m: GammaMarket) -> Option<ActiveMarket> {
    // Check if market ended
    let end_time = m.end_date.unwrap();
    if end_time <= Utc::now() {
        return None;
    }

    let start_time = m.start_date.unwrap();
    let question_id = m.question_id.unwrap().to_string();
    let condition_id = m.condition_id.unwrap().to_string();

    let clob_token_ids = m.clob_token_ids.unwrap();
    let up_token_id = clob_token_ids[0];
    let down_token_id = clob_token_ids[1];

    let outcome_prices = m.outcome_prices.unwrap();
    let up_price = outcome_prices[0];
    let down_price = outcome_prices[1];

    Some(ActiveMarket {
        question_id,
        condition_id,
        start_time,
        end_time,
        up_token_id,
        down_token_id,
        up_price,
        down_price,
    })
}

pub struct MarketTracker {
    pub current: Option<ActiveMarket>,
}

impl MarketTracker {
    pub fn new() -> Self {
        Self { current: None }
    }

    pub async fn refresh(&mut self) -> Result<bool> {
        let market = get_current_btc_5min_market().await?;
        let next = {
            let parsed = try_parse(market);
            if parsed.is_none() {
                eprintln!("[tracker] failed to parse market");
            }
            parsed
        };
        if next.is_none() {
            eprintln!("[tracker] no active BTC 5-min market right now");
        }

        let switched = match (&self.current, &next) {
            (Some(old), Some(new)) => old.condition_id != new.condition_id,
            (None, Some(_)) => true,
            _ => false,
        };

        self.current = next;
        Ok(switched)
    }

    pub fn needs_refresh(&self) -> bool {
        match &self.current {
            None => true,
            Some(m) => m.is_expired(),
        }
    }
}
