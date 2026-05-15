use anyhow::{Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardResponse {
    pub total_value: String,
    pub p_usd_balance: String,
    pub usdc_balance: String,
    pub wallet_count: usize,
    pub active_follow: bool,
    pub running_target: Option<String>,
    pub positions: Vec<PositionItem>,
    pub feed: Vec<String>,
    pub history_pnl: Option<HistoryPnlResponse>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPnlResponse {
    pub total_pnl: String,
    pub realized_pnl: String,
    pub settlement_pnl: String,
    pub unrealized_pnl: String,
    pub total_fees: String,
    pub total_volume: String,
    pub token_results: std::collections::HashMap<String, String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ActivityItem {
    #[serde(rename = "type")]
    pub activity_type: String,
    pub asset: String,
    pub usdc_size: f64,
    pub size: f64,
}

pub async fn activity(wallet: &str) -> Result<Vec<ActivityItem>> {
    let client = Client::builder().user_agent("Mozilla/5.0").build()?;
    let response = client
        .get("https://data-api.polymarket.com/activity")
        .query(&[("user", wallet), ("limit", "1000")])
        .send()
        .await?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        eprintln!("Activity API failed: {} - {}", status, body);
        return Ok(Vec::new());
    }

    let val: Value = response.json().await.unwrap_or_default();

    let items_array = val
        .as_array()
        .or_else(|| val.get("data").and_then(|d| d.as_array()))
        .or_else(|| val.get("items").and_then(|d| d.as_array()))
        .or_else(|| val.get("history").and_then(|d| d.as_array()))
        .or_else(|| val.get("activities").and_then(|d| d.as_array()));

    let mut activities = Vec::new();
    if let Some(items) = items_array {
        for item in items {
            let act_type = pick_string(item, &["type"]).unwrap_or_default();
            let asset = pick_string(item, &["asset", "token_id", "tokenId"]).unwrap_or_default();
            let usdc_size = pick_number(item, &["usdcSize", "amount"])
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(0.0);
            let size = pick_number(item, &["size"])
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(0.0);
            activities.push(ActivityItem {
                activity_type: act_type,
                asset,
                usdc_size,
                size,
            });
        }
    } else {
        eprintln!("Activity API returned non-array: {:?}", val);
    }
    Ok(activities)
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PositionItem {
    pub market: String,
    pub outcome: String,
    pub value: String,
    pub size: String,
    pub current_price: String,
    pub cash_pnl: String,
    pub percent_pnl: String,
    pub condition_id: Option<String>,
    pub icon: Option<String>,
    pub avg_price: Option<String>,
}

pub async fn position_value(wallet: &str) -> Result<String> {
    let response: Value = Client::new()
        .get("https://data-api.polymarket.com/value")
        .header("User-Agent", "Mozilla/5.0")
        .query(&[("user", wallet)])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let value = response
        .as_array()
        .and_then(|items| items.first())
        .and_then(|item| item.get("value"))
        .and_then(Value::as_f64)
        .unwrap_or_default();

    Ok(format!("{value:.2}"))
}

pub async fn positions(wallet: &str) -> Result<Vec<PositionItem>> {
    let client = Client::builder().user_agent("Mozilla/5.0").build()?;

    // 第一次尝试：包含 sortBy=CURRENT
    let mut response = client
        .get("https://data-api.polymarket.com/positions")
        .query(&[
            ("user", wallet),
            ("sizeThreshold", "0"),
            ("limit", "50"),
            ("sortBy", "CURRENT"),
            ("sortDirection", "DESC"),
        ])
        .send()
        .await?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        eprintln!("Full positions request failed: {} - {}", status, body);

        // 如果失败，降级为最小参数请求
        response = client
            .get("https://data-api.polymarket.com/positions")
            .query(&[("user", wallet)])
            .send()
            .await?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            eprintln!("Minimal positions request failed: {} - {}", status, body);
            anyhow::bail!("Polymarket positions API failed: {} - {}", status, body);
        }
    }

    let json_val: Value = response
        .json()
        .await
        .context("解析 Polymarket positions 响应失败")?;

    let Some(items) = json_val.as_array() else {
        return Ok(Vec::new());
    };

    let mut positions: Vec<PositionItem> = items.iter().map(position_from_value).collect();

    // 仍然在本地做一次价值排序作为兜底
    positions.sort_by(|a, b| {
        let val_a = a.value.parse::<f64>().unwrap_or(0.0);
        let val_b = b.value.parse::<f64>().unwrap_or(0.0);
        val_b
            .partial_cmp(&val_a)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    Ok(positions)
}

fn position_from_value(value: &Value) -> PositionItem {
    PositionItem {
        market: pick_string(value, &["market", "title", "question"])
            .unwrap_or_else(|| "Unknown Market".to_owned()),
        outcome: pick_string(value, &["outcome", "outcomeName", "asset"])
            .unwrap_or_else(|| "-".to_owned()),
        value: pick_number(value, &["value", "currentValue"]).unwrap_or_default(),
        size: pick_number(value, &["size", "quantity"]).unwrap_or_default(),
        current_price: pick_number(value, &["curPrice", "currentPrice", "price"])
            .unwrap_or_default(),
        cash_pnl: pick_number(value, &["cashPnl", "pnl", "profit"]).unwrap_or_default(),
        percent_pnl: pick_number(value, &["percentPnl", "percentPnlOpen", "pnlPercent"])
            .unwrap_or_default(),
        condition_id: pick_string(value, &["conditionId", "condition_id"]),
        icon: pick_string(value, &["icon", "image"]),
        avg_price: pick_number(value, &["avgPrice", "initialPrice", "entryPrice"]),
    }
}

fn pick_string(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
        .map(ToOwned::to_owned)
}

fn pick_number(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        let item = value.get(*key)?;
        if let Some(number) = item.as_f64() {
            Some(format!("{number:.2}"))
        } else {
            item.as_str().map(ToOwned::to_owned)
        }
    })
}
