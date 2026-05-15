use anyhow::Result;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::time::{Duration, sleep};
use tokio_tungstenite::{connect_async, tungstenite::protocol::Message};

pub async fn start_user_ws_listener(api_key: String, secret: String, passphrase: String) {
    tokio::spawn(async move {
        loop {
            if let Err(e) = connect_and_listen(&api_key, &secret, &passphrase).await {
                eprintln!("User WS error: {}, retrying in 5s...", e);
                sleep(Duration::from_secs(5)).await;
            }
        }
    });
}

async fn connect_and_listen(api_key: &str, secret: &str, passphrase: &str) -> Result<()> {
    let url = "wss://ws-subscriptions-clob.polymarket.com/ws/user";
    let (ws_stream, _) = connect_async(url).await?;
    let (mut write, mut read) = ws_stream.split();

    // Polymarket 最新 User Channel 订阅格式
    let auth_msg = json!({
        "type": "user",
        "auth": {
            "apiKey": api_key,
            "secret": secret,
            "passphrase": passphrase
        },
        "markets": [] // 传 condition_id 列表，空数组表示订阅所有
    });

    write
        .send(Message::Text(auth_msg.to_string().into()))
        .await?;
    println!("已连接 Polymarket User WebSocket，等待订单/成交数据...");

    while let Some(msg) = read.next().await {
        let msg = msg?;
        match msg {
            Message::Text(text) => {
                let parsed: Value = serde_json::from_str(&text).unwrap_or(json!({}));
                let msg_type = parsed
                    .get("type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown");

                println!("User WS Received JSON: {}", text);

                match msg_type {
                    "trade" => {
                        // 处理成交事件
                    }
                    "order" => {
                        // 处理订单事件
                    }
                    _ => {}
                }
            }
            Message::Ping(ping) => {
                println!("User WS Received Ping, sending Pong...");
                write.send(Message::Pong(ping)).await?;
            }
            Message::Pong(_) => {
                println!("User WS Received Pong");
            }
            Message::Close(reason) => {
                println!("User WS Closed: {:?}", reason);
                break;
            }
            _ => {}
        }
    }

    Ok(())
}
