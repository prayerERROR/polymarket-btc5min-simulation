use std::{
    fs::{File, OpenOptions},
    io::Write,
    time::{SystemTime, UNIX_EPOCH},
};

use rust_decimal::prelude::ToPrimitive;

use crate::config::*;
use crate::polymarket::BookSnapshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderType {
    LimitBuy,
    MarketSell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderStatus {
    Pending,
    Filled,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitReason {
    SignalExit,
    ForceExit,
    MarketRolled,
}

#[derive(Debug, Clone)]
pub struct Fill {
    pub side: Side,
    pub order_type: OrderType,
    pub shares: u32,
    pub price: f64,
    pub ts_ms: u64,
    pub secs_left: u64,
}

#[derive(Debug, Clone)]
pub struct Position {
    pub market_id: String,
    pub entry: Fill,
}

#[derive(Debug, Clone)]
pub struct ClosedTrade {
    pub market_id: String,
    pub entry: Fill,
    pub exit: Fill,
    pub pnl: f64,
    pub exit_reason: ExitReason,
}

#[derive(Debug, Clone)]
pub struct PendingOrder {
    pub market_id: String,
    pub side: Side,
    pub order_type: OrderType,
    pub shares: u32,
    pub submit_ts_ms: u64,
    pub deliver_ts_ms: u64,
    pub limit_price: Option<f64>, // only for LimitBuy
    pub signal_reason: String,
    pub signal_fair: f64,
    pub signal_bid: f64,
    pub signal_ask: f64,
    pub signal_secs_left: u64,
    pub status: OrderStatus,
}

pub struct StrategyState {
    pub traded_market_id: Option<String>,
    pub position: Option<Position>,
    pub pending_entry: Option<PendingOrder>,
    pub pending_exit: Option<PendingOrder>,
    pub closed: Vec<ClosedTrade>,
    pub sim_start_ms: u64,
    log_file: File,
}

impl StrategyState {
    pub fn new() -> anyhow::Result<Self> {
        let log_file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_path())?;

        let mut s = Self {
            traded_market_id: None,
            position: None,
            pending_entry: None,
            pending_exit: None,
            closed: Vec::new(),
            sim_start_ms: now_ms(),
            log_file,
        };

        s.log_line("============================================================");
        s.log_line(&format!(
            "SIM_START sim_seconds={} latency_ms={} min_hold_secs={} edge_cents={:.1}",
            SIMULATION_SECONDS,
            POLY_LATENCY_MS,
            MIN_HOLD_SECS,
            EDGE_THRESHOLD * 100.0
        ));

        Ok(s)
    }

    pub fn simulation_done(&self, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.sim_start_ms) >= SIMULATION_SECONDS * 1000
    }

    pub fn on_market_switch(&mut self, new_market_id: &str, secs_left: u64) {
        if let Some(mut p) = self.pending_entry.take() {
            p.status = OrderStatus::Cancelled;
            self.log_line(&format!(
                "ENTRY_CANCEL market={} reason=market_switch pending_side={:?} pending_type={:?}",
                p.market_id, p.side, p.order_type
            ));
        }

        if let Some(mut p) = self.pending_exit.take() {
            p.status = OrderStatus::Cancelled;
            self.log_line(&format!(
                "EXIT_CANCEL market={} reason=market_switch pending_side={:?} pending_type={:?}",
                p.market_id, p.side, p.order_type
            ));
        }

        if let Some(pos) = self.position.take() {
            let exit = Fill {
                side: pos.entry.side,
                order_type: OrderType::MarketSell,
                shares: pos.entry.shares,
                price: pos.entry.price,
                ts_ms: now_ms(),
                secs_left,
            };
            let pnl = calc_pnl(&pos.entry, &exit);

            self.log_line(&format!(
                "FORCED_CLOSE market={} reason=market_switch side={:?} shares={} entry_px={:.4} exit_px={:.4} pnl={:.4}",
                pos.market_id,
                pos.entry.side,
                pos.entry.shares,
                pos.entry.price,
                exit.price,
                pnl
            ));

            self.closed.push(ClosedTrade {
                market_id: pos.market_id,
                entry: pos.entry,
                exit,
                pnl,
                exit_reason: ExitReason::MarketRolled,
            });
        }

        self.traded_market_id = None;
        self.log_line(&format!(
            "MARKET_SWITCH new_market={} secs_left={}",
            new_market_id, secs_left
        ));
    }

    pub fn process_pending_orders(
        &mut self,
        _market_id: &str,
        secs_left: u64,
        up_book: &BookSnapshot,
        down_book: &BookSnapshot,
        now_ms: u64,
    ) {
        if let Some(mut p) = self.pending_entry.clone() {
            if now_ms >= p.deliver_ts_ms {
                let book = match p.side {
                    Side::Up => up_book,
                    Side::Down => down_book,
                };
                let current_ask = dec_to_f64(book.best_ask);

                match p.order_type {
                    OrderType::LimitBuy => {
                        let limit_px = p.limit_price.unwrap_or(0.0);

                        if current_ask > 0.0 && current_ask <= limit_px {
                            p.status = OrderStatus::Filled;

                            let fill = Fill {
                                side: p.side,
                                order_type: p.order_type,
                                shares: p.shares,
                                price: current_ask,
                                ts_ms: now_ms,
                                secs_left,
                            };

                            self.log_line(&format!(
                                "ENTRY_FILLED market={} side={:?} type={:?} shares={} signal_fair={:.4} signal_bid={:.4} signal_ask={:.4} limit_px={:.4} fill_px={:.4} signal_secs_left={} fill_secs_left={} reason=\"{}\" latency_ms={}",
                                p.market_id,
                                p.side,
                                p.order_type,
                                p.shares,
                                p.signal_fair,
                                p.signal_bid,
                                p.signal_ask,
                                limit_px,
                                fill.price,
                                p.signal_secs_left,
                                secs_left,
                                p.signal_reason,
                                now_ms.saturating_sub(p.submit_ts_ms),
                            ));

                            self.position = Some(Position {
                                market_id: p.market_id.clone(),
                                entry: fill,
                            });
                        } else {
                            p.status = OrderStatus::Cancelled;

                            self.log_line(&format!(
                                "ENTRY_CANCEL market={} side={:?} type={:?} shares={} signal_ask={:.4} limit_px={:.4} live_ask_on_arrival={:.4} reason=\"limit_not_marketable_after_latency\" latency_ms={}",
                                p.market_id,
                                p.side,
                                p.order_type,
                                p.shares,
                                p.signal_ask,
                                limit_px,
                                current_ask,
                                now_ms.saturating_sub(p.submit_ts_ms),
                            ));
                        }
                    }
                    OrderType::MarketSell => {}
                }

                self.pending_entry = None;
            }
        }

        if let Some(mut p) = self.pending_exit.clone() {
            if now_ms >= p.deliver_ts_ms {
                let Some(pos) = self.position.take() else {
                    self.log_line("EXIT_DROP reason=no_open_position_at_fill_time");
                    self.pending_exit = None;
                    return;
                };

                let book = match p.side {
                    Side::Up => up_book,
                    Side::Down => down_book,
                };
                let current_bid = dec_to_f64(book.best_bid);

                p.status = OrderStatus::Filled;

                let exit = Fill {
                    side: p.side,
                    order_type: OrderType::MarketSell,
                    shares: p.shares,
                    price: current_bid,
                    ts_ms: now_ms,
                    secs_left,
                };
                let pnl = calc_pnl(&pos.entry, &exit);

                let exit_reason = if p.signal_reason.contains("force_exit") {
                    ExitReason::ForceExit
                } else {
                    ExitReason::SignalExit
                };

                self.log_line(&format!(
                    "EXIT_FILLED market={} side={:?} type={:?} shares={} signal_fair={:.4} signal_bid={:.4} signal_ask={:.4} fill_px={:.4} signal_secs_left={} fill_secs_left={} reason=\"{}\" latency_ms={} pnl={:.4}",
                    p.market_id,
                    p.side,
                    p.order_type,
                    p.shares,
                    p.signal_fair,
                    p.signal_bid,
                    p.signal_ask,
                    exit.price,
                    p.signal_secs_left,
                    secs_left,
                    p.signal_reason,
                    now_ms.saturating_sub(p.submit_ts_ms),
                    pnl,
                ));

                self.closed.push(ClosedTrade {
                    market_id: pos.market_id,
                    entry: pos.entry,
                    exit,
                    pnl,
                    exit_reason,
                });

                self.pending_exit = None;
            }
        }
    }

    pub fn maybe_signal_entry(
        &mut self,
        market_id: &str,
        secs_left: u64,
        fair_up: f64,
        fair_down: f64,
        up_book: &BookSnapshot,
        down_book: &BookSnapshot,
        now_ms: u64,
    ) {
        if self.position.is_some() || self.pending_entry.is_some() || self.pending_exit.is_some() {
            return;
        }

        if self.traded_market_id.as_deref() == Some(market_id) {
            return;
        }

        if !in_entry_window(secs_left) {
            return;
        }

        let up_bid = dec_to_f64(up_book.best_bid);
        let up_ask = dec_to_f64(up_book.best_ask);
        let down_bid = dec_to_f64(down_book.best_bid);
        let down_ask = dec_to_f64(down_book.best_ask);

        let up_edge = fair_up - up_ask;
        let down_edge = fair_down - down_ask;

        let candidate = if up_edge >= EDGE_THRESHOLD && up_edge >= down_edge {
            Some((Side::Up, fair_up, up_bid, up_ask, up_edge))
        } else if down_edge >= EDGE_THRESHOLD {
            Some((Side::Down, fair_down, down_bid, down_ask, down_edge))
        } else {
            None
        };

        let Some((side, fair, bid, ask, edge)) = candidate else {
            return;
        };

        if !(0.0..1.0).contains(&ask) {
            return;
        }

        let shares = calc_limit_buy_shares(ask);
        if shares == 0 {
            return;
        }

        let reason = format!(
            "entry_signal fair_minus_ask_cents={:.2} threshold_cents={:.2}",
            edge * 100.0,
            EDGE_THRESHOLD * 100.0
        );

        self.log_line(&format!(
            "ENTRY_SIGNAL market={} side={:?} fair={:.4} bid={:.4} ask={:.4} edge_cents={:.2} shares={} secs_left={} reason=\"{}\"",
            market_id, side, fair, bid, ask, edge * 100.0, shares, secs_left, reason
        ));

        self.pending_entry = Some(PendingOrder {
            market_id: market_id.to_string(),
            side,
            order_type: OrderType::LimitBuy,
            shares,
            submit_ts_ms: now_ms,
            deliver_ts_ms: now_ms + POLY_LATENCY_MS,
            limit_price: Some(ask),
            signal_reason: reason,
            signal_fair: fair,
            signal_bid: bid,
            signal_ask: ask,
            signal_secs_left: secs_left,
            status: OrderStatus::Pending,
        });

        self.traded_market_id = Some(market_id.to_string());

        self.log_line(&format!(
            "ENTRY_SUBMIT market={} side={:?} type=LimitBuy shares={} limit_px={:.4} deliver_in_ms={}",
            market_id, side, shares, ask, POLY_LATENCY_MS
        ));
    }

    pub fn maybe_signal_exit(
        &mut self,
        market_id: &str,
        secs_left: u64,
        fair_up: f64,
        fair_down: f64,
        up_book: &BookSnapshot,
        down_book: &BookSnapshot,
        now_ms: u64,
    ) {
        if self.pending_exit.is_some() {
            return;
        }

        let Some(pos) = &self.position else {
            return;
        };

        if pos.market_id != market_id {
            return;
        }

        let entry_side = pos.entry.side;
        let entry_shares = pos.entry.shares;
        let entry_price = pos.entry.price;
        let entry_ts_ms = pos.entry.ts_ms;

        let held_secs = now_ms.saturating_sub(entry_ts_ms) / 1000;
        if held_secs < MIN_HOLD_SECS {
            return;
        }

        let (fair, bid, ask) = match entry_side {
            Side::Up => (
                fair_up,
                dec_to_f64(up_book.best_bid),
                dec_to_f64(up_book.best_ask),
            ),
            Side::Down => (
                fair_down,
                dec_to_f64(down_book.best_bid),
                dec_to_f64(down_book.best_ask),
            ),
        };

        let profit_take = bid >= entry_price + PROFIT_TAKE_DELTA;
        let force_exit = secs_left <= FORCE_EXIT_SECS_LEFT;
        let edge_gone = fair <= bid;

        if !(profit_take || force_exit || edge_gone) {
            return;
        }

        let reason = if force_exit {
            format!(
                "force_exit secs_left={} hold_secs={} bid={:.4} entry_px={:.4}",
                secs_left, held_secs, bid, entry_price
            )
        } else if profit_take {
            format!(
                "profit_take hold_secs={} bid={:.4} entry_px={:.4}",
                held_secs, bid, entry_price
            )
        } else {
            format!(
                "edge_gone hold_secs={} fair={:.4} bid={:.4}",
                held_secs, fair, bid
            )
        };

        self.log_line(&format!(
            "EXIT_SIGNAL market={} side={:?} fair={:.4} bid={:.4} ask={:.4} shares={} secs_left={} reason=\"{}\"",
            market_id, entry_side, fair, bid, ask, entry_shares, secs_left, reason
        ));

        self.pending_exit = Some(PendingOrder {
            market_id: market_id.to_string(),
            side: entry_side,
            order_type: OrderType::MarketSell,
            shares: entry_shares,
            submit_ts_ms: now_ms,
            deliver_ts_ms: now_ms + POLY_LATENCY_MS,
            limit_price: None,
            signal_reason: reason,
            signal_fair: fair,
            signal_bid: bid,
            signal_ask: ask,
            signal_secs_left: secs_left,
            status: OrderStatus::Pending,
        });

        self.log_line(&format!(
            "EXIT_SUBMIT market={} side={:?} type=MarketSell shares={} deliver_in_ms={}",
            market_id, entry_side, entry_shares, POLY_LATENCY_MS
        ));
    }

    pub fn print_summary(&mut self) {
        let total_pnl: f64 = self.closed.iter().map(|t| t.pnl).sum();
        let wins = self.closed.iter().filter(|t| t.pnl > 0.0).count();
        let losses = self.closed.len().saturating_sub(wins);

        println!(
            "[paper][summary] trades={} wins={} losses={} total_pnl={:.4}",
            self.closed.len(),
            wins,
            losses,
            total_pnl
        );
    }

    pub fn flush_summary_to_log(&mut self) {
        let total_pnl: f64 = self.closed.iter().map(|t| t.pnl).sum();
        let wins = self.closed.iter().filter(|t| t.pnl > 0.0).count();
        let losses = self.closed.len().saturating_sub(wins);

        self.log_line(&format!(
            "SIM_END trades={} wins={} losses={} total_pnl={:.4}",
            self.closed.len(),
            wins,
            losses,
            total_pnl
        ));
    }

    fn log_line(&mut self, s: &str) {
        let ts = now_ms();
        let line = format!("[{}] {}\n", ts, s);
        let _ = self.log_file.write_all(line.as_bytes());
        let _ = self.log_file.flush();
    }
}

fn in_entry_window(secs_left: u64) -> bool {
    secs_left <= ENTRY_START_SECS_LEFT && secs_left >= ENTRY_END_SECS_LEFT
}

fn calc_limit_buy_shares(price: f64) -> u32 {
    if price <= 0.0 {
        return 0;
    }

    let min_shares_for_notional = (MIN_BUY_NOTIONAL_USD / price).ceil() as u32;
    MIN_LIMIT_SHARES.max(min_shares_for_notional)
}

fn calc_pnl(entry: &Fill, exit: &Fill) -> f64 {
    let shares = entry.shares as f64;
    (exit.price - entry.price) * shares
}

fn dec_to_f64(d: rust_decimal::Decimal) -> f64 {
    d.to_f64().unwrap_or(0.0)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}
