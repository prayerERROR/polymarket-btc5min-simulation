use anyhow::Result;
use chrono::Utc;
use futures_util::StreamExt;
use tokio::sync::watch;

use polymarket_client_sdk::{
    clob::ws::Client as WsClient,
    gamma::{
        Client as GammaClient,
        types::{request::MarketsRequest, response::Market as GammeMarket},
    },
    types::{Decimal, U256},
};

// Fetch btc 5min market
pub async fn get_current_btc_5min_market() -> Result<GammeMarket> {
    // calculate timestamp
    let now = Utc::now();
    let now_ts = now.timestamp();
    let market_ts = now_ts - now_ts % 300;
    let market_slug = format!("btc-updown-5m-{}", market_ts);
    eprintln!("[poly] fetching market slug: {market_slug}");

    // query with gamma client
    let gamma_client = GammaClient::default();
    let req = MarketsRequest::builder().slug(vec![market_slug]).build();
    let markets = gamma_client.markets(&req).await?;
    let curr_market = markets.first().unwrap();

    Ok(curr_market.clone())
}

// Order book
#[derive(Debug, Clone, Default)]
pub struct BookSnapshot {
    pub best_bid: Decimal, // highest price someone pays for YES (0-1)
    pub best_ask: Decimal, // lowest price someone sells YES for (0-1)
    pub mid: Decimal,
    pub spread: Decimal,
}

//
pub fn spawn_book_feed(
    up_token_id: U256,
    down_token_id: U256,
) -> (watch::Receiver<BookSnapshot>, watch::Receiver<BookSnapshot>) {
    let (up_tx, up_rx) = watch::channel(BookSnapshot::default());
    let (down_tx, down_rx) = watch::channel(BookSnapshot::default());

    tokio::spawn(async move {
        eprintln!("[poly-ws] spawned, up={up_token_id} down={down_token_id}");
        loop {
            let ws = WsClient::default();
            let asset_ids = vec![up_token_id.clone(), down_token_id.clone()];

            match ws.subscribe_orderbook(asset_ids) {
                Ok(stream) => {
                    eprintln!("[poly-ws] connected, listening for book updates");
                    let mut stream = Box::pin(stream);

                    while let Some(result) = stream.next().await {
                        match result {
                            Ok(book) => {
                                let best_bid = book
                                    .bids
                                    .iter()
                                    .map(|b| b.price)
                                    .max()
                                    .unwrap_or(Decimal::ZERO);
                                let best_ask = book
                                    .asks
                                    .iter()
                                    .map(|a| a.price)
                                    .min()
                                    .unwrap_or(Decimal::ONE);
                                let snap = BookSnapshot {
                                    best_bid,
                                    best_ask,
                                    mid: (best_bid + best_ask) / Decimal::TWO,
                                    spread: best_ask - best_bid,
                                };

                                if book.asset_id == up_token_id {
                                    let _ = up_tx.send(snap);
                                } else if book.asset_id == down_token_id {
                                    let _ = down_tx.send(snap);
                                }
                            }
                            Err(e) => {
                                eprintln!("[poly-ws] stream error: {e}");
                                break;
                            }
                        }
                    }
                    eprintln!("[poly-ws] stream closed, reconnecting in 2s...");
                }
                Err(e) => {
                    eprintln!("[poly-ws] subscribe failed: {e}, retrying in 2s...");
                }
            }

            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
    });

    (up_rx, down_rx)
}
