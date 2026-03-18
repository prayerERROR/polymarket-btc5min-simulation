mod binance;
mod config;
mod display;
mod market_tracker;
mod polymarket;
mod pricer;
mod strategy;

use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Context;
use binance::spawn_price_feed;
use config::*;
use display::{print_market_switch, render_dashboard};
use market_tracker::MarketTracker;
use polymarket::spawn_book_feed;
use pricer::{prob_down, prob_up};
use strategy::StrategyState;

const ANNUALISED_VOL: f64 = 0.80;
const LOOP_INTERVAL_MS: u64 = 200;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    println!("Starting BTC arb bot...");
    println!(
        "Config: sim_seconds={} latency_ms={} hold_secs={} edge_cents={:.1}",
        SIMULATION_SECONDS,
        POLY_LATENCY_MS,
        MIN_HOLD_SECS,
        EDGE_THRESHOLD * 100.0
    );

    let price_rx = spawn_price_feed();
    let mut tracker = MarketTracker::new();
    let mut strategy = StrategyState::new()?;

    println!("Fetching active Polymarket BTC 5-min markets...");
    tracker.refresh().await?;

    if tracker.current.is_none() {
        eprintln!("No active BTC 5-min markets found. Retrying in 30s...");
    }

    let (mut up_book_rx, mut down_book_rx) = {
        if let Some(m) = &tracker.current {
            let (u, d) = spawn_book_feed(m.up_token_id.clone(), m.down_token_id.clone());
            (Some(u), Some(d))
        } else {
            (None, None)
        }
    };

    let mut candle_open_price = 0.0f64;
    let mut last_condition_id = String::new();

    let mut interval = tokio::time::interval(std::time::Duration::from_millis(LOOP_INTERVAL_MS));

    loop {
        interval.tick().await;

        let now_ms = current_time_ms();

        if strategy.simulation_done(now_ms) {
            println!("Simulation finished.");
            strategy.print_summary();
            strategy.flush_summary_to_log();
            break;
        }

        if tracker.needs_refresh() {
            let old_question = tracker
                .current
                .as_ref()
                .map(|m| m.question_id.clone())
                .unwrap_or_default();

            match tracker.refresh().await {
                Ok(switched) => {
                    if switched {
                        let new_question = tracker
                            .current
                            .as_ref()
                            .map(|m| m.question_id.as_str())
                            .unwrap_or("(none)");
                        print_market_switch(&old_question, new_question);
                        candle_open_price = 0.0;

                        if let Some(m) = &tracker.current {
                            strategy.on_market_switch(&m.condition_id, m.secs_to_close());

                            let (u, d) =
                                spawn_book_feed(m.up_token_id.clone(), m.down_token_id.clone());
                            up_book_rx = Some(u);
                            down_book_rx = Some(d);
                        }
                    }
                }
                Err(e) => {
                    eprintln!("[tracker] refresh error: {e}");
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    continue;
                }
            }
        }

        let market = match &tracker.current {
            Some(m) => m.clone(),
            None => {
                println!("Waiting for market...");
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                continue;
            }
        };

        let tick = price_rx.borrow().clone();
        let spot = tick.price;
        if spot == 0.0 {
            continue;
        }

        let lag_ms = now_ms as i64 - tick.exchange_ts_ms as i64;

        if market.condition_id != last_condition_id {
            candle_open_price = spot;
            last_condition_id = market.condition_id.clone();
            strategy.on_market_switch(&market.condition_id, market.secs_to_close());
        }

        if candle_open_price == 0.0 {
            candle_open_price = spot;
        }

        let up_book = up_book_rx
            .as_ref()
            .context("up book receiver missing")?
            .borrow()
            .clone();
        let down_book = down_book_rx
            .as_ref()
            .context("down book receiver missing")?
            .borrow()
            .clone();

        let secs = market.secs_to_close();
        let fair_up = prob_up(spot, candle_open_price, secs as f64, ANNUALISED_VOL);
        let fair_down = prob_down(spot, candle_open_price, secs as f64, ANNUALISED_VOL);

        strategy.process_pending_orders(&market.condition_id, secs, &up_book, &down_book, now_ms);

        strategy.maybe_signal_entry(
            &market.condition_id,
            secs,
            fair_up,
            fair_down,
            &up_book,
            &down_book,
            now_ms,
        );

        strategy.maybe_signal_exit(
            &market.condition_id,
            secs,
            fair_up,
            fair_down,
            &up_book,
            &down_book,
            now_ms,
        );

        render_dashboard(
            &market.question_id,
            spot,
            candle_open_price,
            secs,
            fair_up,
            fair_down,
            &up_book,
            &down_book,
            lag_ms,
            market.phase(),
        );

        strategy.print_summary();
    }

    Ok(())
}

fn current_time_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}
