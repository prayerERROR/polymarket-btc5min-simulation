use futures_util::StreamExt;
use serde::Deserialize;
use tokio::sync::watch;
use tokio_tungstenite::connect_async;

const BINANCE_WS: &str = "wss://stream.binance.com:9443/ws/btcusdt@trade";

// RawTrade
#[derive(Debug, Deserialize)]
struct RawTrade {
    #[serde(rename = "p")]
    price: String,
    #[serde(rename = "T")]
    time: u64,
}

// Latest price tick
#[derive(Debug, Clone, Default)]
pub struct PriceTick {
    // BTC/USDT mid price in USD
    pub price: f64,
    // Exchange-side timestamp in milliseconds
    pub exchange_ts_ms: u64,
}

// trade stream and publishes the latest price into a watch channel.
// The task reconnects automatically on disconnect.
pub fn spawn_price_feed() -> watch::Receiver<PriceTick> {
    let (tx, rx) = watch::channel(PriceTick::default());

    tokio::spawn(async move {
        loop {
            match connect_async(BINANCE_WS).await {
                Ok((ws, _)) => {
                    println!("[binance] connected to trade stream");
                    let (_, mut read) = ws.split();

                    while let Some(msg) = read.next().await {
                        match msg {
                            Ok(tokio_tungstenite::tungstenite::Message::Text(text)) => {
                                if let Ok(trade) = serde_json::from_str::<RawTrade>(&text) {
                                    if let Ok(price) = trade.price.parse::<f64>() {
                                        let _ = tx.send(PriceTick {
                                            price,
                                            exchange_ts_ms: trade.time,
                                        });
                                    }
                                }
                            }
                            Err(e) => {
                                eprintln!("[binance] ws error: {e}");
                                break;
                            }
                            _ => {}
                        }
                    }

                    eprintln!("[binance] stream closed, reconnecting in 2s...");
                }
                Err(e) => {
                    eprintln!("[binance] connect failed: {e}, retrying in 2s...");
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
    });

    rx
}
