//! 跟单核心引擎模块
//!
//! 包含 WebSocket 监听、消息解析分发、下单执行等跟单主循环逻辑。

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use futures_util::{SinkExt, StreamExt};
use polymarket_client_sdk_v2::auth::{Normal, Signer, state::Authenticated};
use polymarket_client_sdk_v2::clob::Client as ClobClient;
use polymarket_client_sdk_v2::clob::types::{Amount, OrderType, Side, TickSize};
use polymarket_client_sdk_v2::types::Decimal;
use serde_json::{Value, json};
use tokio::sync::{
    Semaphore,
    mpsc::{self, error::TrySendError},
};
use tokio::time::interval;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

use crate::db;
use crate::order;
use crate::price::*;
use crate::types::*;
use crate::util::*;
use crate::{FOLLOW_QUEUE_CAPACITY, PARSE_QUEUE_CAPACITY, RECENT_EMIT_TTL_MS};

/// 统一包装主循环，方便后面扩展不同 signer 实现。
pub async fn run_forever<S>(
    config: Config,
    client: ClobClient<Authenticated<Normal>>,
    signer: S,
    user_id: u64,
) -> Result<()>
where
    S: Signer + Clone + Send + Sync + 'static,
{
    run_forever_impl(config, client, signer, user_id).await
}

/// 启动解析 worker、下单 worker，并在断线后自动重连。
async fn run_forever_impl<S: Signer>(
    config: Config,
    client: ClobClient<Authenticated<Normal>>,
    signer: S,
    user_id: u64,
) -> Result<()>
where
    S: Signer + Clone + Send + Sync + 'static,
{
    let state = Arc::new(Mutex::new(DedupeState::default()));
    let (follow_tx, follow_rx) = mpsc::channel(FOLLOW_QUEUE_CAPACITY);
    let (parse_tx, parse_rx) = mpsc::channel(PARSE_QUEUE_CAPACITY);
    let mut tasks = tokio::task::JoinSet::new();

    {
        let config = config.clone();
        let target_address = normalize_hex(&config.target_user.to_string());
        let follow_tx = follow_tx.clone();
        let state = state.clone();
        tasks.spawn(async move {
            parse_message_dispatcher(parse_rx, config, target_address, follow_tx, state, user_id)
                .await;
            bail!("parse_message_dispatcher 已退出")
        });
    }

    {
        let config = config.clone();
        let client = client.clone();
        let signer = signer.clone();
        tasks.spawn(async move {
            follow_order_dispatcher(follow_rx, config, client, signer, user_id).await;
            bail!("follow_order_dispatcher 已退出")
        });
    }

    for source in config.ws_sources.clone() {
        let parse_tx = parse_tx.clone();
        let ping_secs = config.ping_secs;
        tasks.spawn(async move { run_listener_forever(source, ping_secs, parse_tx).await });
    }

    drop(parse_tx);
    drop(follow_tx);

    while let Some(joined) = tasks.join_next().await {
        match joined {
            Ok(Ok(())) => bail!("follow 后台任务意外正常退出"),
            Ok(Err(err)) => return Err(err),
            Err(err) => bail!("follow 后台任务 panic: {err}"),
        }
    }

    bail!("follow 后台任务已全部退出")
}

/// 把 WebSocket 收到的消息送给解析 worker 做有界并发处理。
async fn parse_message_dispatcher(
    mut parse_rx: mpsc::Receiver<ParseMessage>,
    config: Config,
    target_address: String,
    follow_tx: mpsc::Sender<FollowTask>,
    state: Arc<Mutex<DedupeState>>,
    user_id: u64,
) {
    let semaphore = Arc::new(Semaphore::new(config.follow_workers.max(1)));

    while let Some(message) = parse_rx.recv().await {
        let permit = match semaphore.clone().acquire_owned().await {
            Ok(permit) => permit,
            Err(_) => break,
        };

        let config = config.clone();
        let target_address = target_address.clone();
        let follow_tx = follow_tx.clone();
        let state = state.clone();
        tokio::spawn(async move {
            let _permit = permit;
            if let Err(err) = handle_text_message(
                &message.text,
                message.received_at_ms,
                &message.source_label,
                &target_address,
                &config,
                &follow_tx,
                &state,
                user_id,
            ) {
                eprintln!(
                    "{}",
                    json!({
                        "type": "follow_parse_error",
                        "source": message.source_label,
                        "error": err.to_string(),
                        "local_time": now_local(),
                    })
                );
            }
        });
    }
}

/// 把已经确认要跟的任务交给下单 worker 做有界并发执行。
async fn follow_order_dispatcher<S: Signer>(
    mut follow_rx: mpsc::Receiver<FollowTask>,
    config: Config,
    client: ClobClient<Authenticated<Normal>>,
    signer: S,
    user_id: u64,
) where
    S: Signer + Clone + Send + Sync + 'static,
{
    let semaphore = Arc::new(Semaphore::new(config.follow_workers.max(1)));

    while let Some(task) = follow_rx.recv().await {
        let permit = match semaphore.clone().acquire_owned().await {
            Ok(permit) => permit,
            Err(_) => break,
        };

        let config = config.clone();
        let client = client.clone();
        let signer = signer.clone();
        tokio::spawn(async move {
            let _permit = permit;
            if let Err(err) = maybe_follow_order(&task, &config, &client, &signer, user_id).await {
                let error_message = err.to_string();
                eprintln!(
                    "{}",
                    json!({
                        "type": "follow_order_error",
                        "source": task.source_label,
                        "tx_hash": task.seen_key.tx_hash,
                        "dedupe_key": task.seen_key.to_string(),
                        "token_id": task.leader.token_id_text,
                        "side": task.leader.side_text,
                        "error": error_message.clone(),
                        "error_at_ms": now_unix_millis().unwrap_or(task.enqueued_at_ms),
                        "local_time": now_local(),
                    })
                );
                spawn_follow_trade_insert(
                    follow_trade_from_task(
                        &task,
                        &config,
                        "failed",
                        Some("order_error"),
                        None,
                        None,
                        Some(error_message),
                        json!({"event": "follow_order_error", "dedupe_key": task.seen_key.to_string()}),
                    ),
                    user_id,
                );
            }
        });
    }
}

/// 建立 WebSocket 连接并持续收包（含自动重连）。
async fn run_listener_forever(
    source: WsSource,
    ping_secs: u64,
    parse_tx: mpsc::Sender<ParseMessage>,
) -> Result<()> {
    let mut backoff_secs = 2_u64;

    loop {
        match run_listener_once(&source, ping_secs, &parse_tx).await {
            Ok(()) => backoff_secs = 2,
            Err(err) => {
                eprintln!(
                    "{}",
                    json!({
                        "type": "follow_warning",
                        "source": source.label.as_str(),
                        "ws_url": source.ws_url.as_str(),
                        "error": err.to_string(),
                        "reconnect_in_secs": backoff_secs,
                        "local_time": now_local(),
                    })
                );
                tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                backoff_secs = (backoff_secs.saturating_mul(2)).min(30);
            }
        }
    }
}

/// 建立一次 WebSocket 连接并持续收包，把原始消息推入解析队列。
async fn run_listener_once(
    source: &WsSource,
    ping_secs: u64,
    parse_tx: &mpsc::Sender<ParseMessage>,
) -> Result<()> {
    let (mut ws, _) = connect_async(source.ws_url.as_str())
        .await
        .with_context(|| format!("连接 WebSocket 失败: {}", source.ws_url))?;

    let subscribe = json!({
        "jsonrpc": "2.0",
        "id": 1_u64,
        "method": "eth_subscribe",
        "params": ["newPendingTransactions", true]
    });

    ws.send(Message::Text(subscribe.to_string().into()))
        .await
        .context("发送订阅请求失败")?;

    let mut heartbeat = interval(Duration::from_secs(ping_secs));
    heartbeat.tick().await;

    loop {
        tokio::select! {
            _ = heartbeat.tick() => {
                ws.send(Message::Ping(Vec::new().into()))
                    .await
                    .context("发送 heartbeat 失败")?;
            }
            maybe_message = ws.next() => {
                let message = maybe_message.context("WebSocket 已关闭")??;
                match message {
                    Message::Text(text) => {
                        let received_at_ms = now_unix_millis()?;
                        match parse_tx.try_send(ParseMessage {
                            text: text.to_string(),
                            received_at_ms,
                            source_label: source.label.clone(),
                        }) {
                            Ok(()) => {}
                            Err(TrySendError::Full(_)) => {
                                eprintln!("{}", json!({
                                    "type": "follow_drop",
                                    "reason": "parse_queue_full",
                                    "source": source.label.as_str(),
                                    "ws_url": source.ws_url.as_str(),
                                    "dropped_at_ms": received_at_ms,
                                    "local_time": now_local(),
                                }));
                            }
                            Err(TrySendError::Closed(_)) => bail!("解析 worker 已关闭"),
                        }
                    }
                    Message::Ping(payload) => {
                        ws.send(Message::Pong(payload)).await.context("回复 ping 失败")?;
                    }
                    Message::Pong(_) => {}
                    Message::Close(frame) => bail!("WebSocket 关闭: {:?}", frame),
                    Message::Binary(_) | Message::Frame(_) => {}
                }
            }
        }
    }
}

/// 解析一条 pending 消息，命中目标地址后生成真正的跟单任务。
fn handle_text_message(
    text: &str,
    ws_recv_at_ms: u64,
    source_label: &str,
    target_address: &str,
    config: &Config,
    follow_tx: &mpsc::Sender<FollowTask>,
    state: &Arc<Mutex<DedupeState>>,
    user_id: u64,
) -> Result<()> {
    let envelope: JsonRpcEnvelope =
        serde_json::from_str(text).with_context(|| format!("解析 WebSocket 消息失败: {text}"))?;

    if let Some(error) = envelope.error {
        bail!("订阅返回错误 {}: {}", error.code, error.message);
    }

    if envelope.id == Some(1) {
        let result = envelope
            .result
            .as_ref()
            .and_then(Value::as_str)
            .context("订阅返回缺少 subscription id")?;
        println!(
            "{}",
            json!({"type":"follow_subscribed","source":source_label,"subscription_id":result,"local_time":now_local()})
        );
        return Ok(());
    }

    if envelope.method.as_deref() != Some("eth_subscription") {
        return Ok(());
    }

    let params = envelope.params.context("eth_subscription 缺少 params")?;
    let pending: PendingTransaction =
        serde_json::from_value(params.result).context("解析 pending transaction 失败")?;

    // 先用 to 白名单挡掉绝大多数无关交易
    let to_normalized = pending.to.as_deref().map(normalize_hex).unwrap_or_default();
    if !config
        .to_filters
        .iter()
        .any(|value| value == &to_normalized)
    {
        return Ok(());
    }

    let input = normalize_hex(&pending.input);
    if input.len() < 10 {
        return Ok(());
    }

    let orders = order::parse_orders_for_target(&input, target_address)?;
    if orders.is_empty() {
        return Ok(());
    }

    let now_ms = now_unix_millis()?;
    let pending_hash = normalize_hex(&pending.hash);
    {
        let mut dedupe = state.lock().expect("dedupe state mutex poisoned");
        dedupe
            .recent_emits
            .retain(|_, emitted_at_ms| now_ms.saturating_sub(*emitted_at_ms) <= RECENT_EMIT_TTL_MS);
    }

    for candidate in orders {
        let seen_key = SeenOrderKey::from_candidate(&pending_hash, &candidate)?;
        let leader = order::leader_from_candidate(candidate)?;
        let recent_key = RecentEmitKey::from_leader(&leader);
        let dedupe_key = seen_key.to_string();
        let parse_latency_ms = now_ms.saturating_sub(ws_recv_at_ms);

        let follow_price = compute_follow_price(
            leader.side,
            leader.price,
            config.price_buffer,
            config.slippage_pct,
        )?;
        let follow_size = compute_follow_size(&leader, follow_price, config)?;

        // 检查价格上限
        if let Some(max_copy_price) = config.max_copy_price {
            if follow_price > max_copy_price {
                if matches!(
                    commit_pending_outcome(
                        state,
                        follow_tx,
                        seen_key.clone(),
                        recent_key,
                        now_ms,
                        PendingOutcome::Skip
                    )?,
                    CommitResult::Skipped
                ) {
                    println!(
                        "{}",
                        json!({
                            "type":"follow_skip","reason":"above_max_copy_price","source":source_label,
                            "dedupe_key":dedupe_key.clone(),"token_id":leader.token_id_text.clone(),
                            "leader_price":leader.price.to_string(),"follow_price":follow_price.to_string(),
                            "price_buffer":config.price_buffer.to_string(),"max_copy_price":max_copy_price.to_string(),
                            "parse_latency_ms":parse_latency_ms,"local_time":now_local(),
                        })
                    );
                    spawn_follow_trade_insert(
                        db::FollowTradeInsert {
                            target_user: config.target_user.to_string(),
                            source: Some(source_label.to_owned()),
                            tx_hash: Some(pending_hash.clone()),
                            dedupe_key: Some(dedupe_key.clone()),
                            token_id: Some(leader.token_id_text.clone()),
                            side: Some(leader.side_text.to_owned()),
                            leader_price: Some(leader.price.to_string()),
                            follow_price: Some(follow_price.to_string()),
                            leader_size: Some(leader.size.to_string()),
                            follow_size: Some(follow_size.to_string()),
                            trade_value_usdc: None,
                            fee_usdc: None,
                            order_id: None,
                            order_status: None,
                            wallet_id: config.execution_wallet_id.clone(),
                            status: "skipped".to_owned(),
                            reason: Some("above_max_copy_price".to_owned()),
                            error_msg: None,
                            raw_json: Some(
                                json!({"event":"follow_skip","max_copy_price":max_copy_price.to_string(),"price_buffer":config.price_buffer.to_string()}),
                            ),
                            local_time: Some(now_local()),
                        },
                        user_id,
                    );
                }
                continue;
            }
        }

        let taker_fee = estimate_btc_5m_taker_fee(leader.side, follow_price, follow_size)?;
        let token_id_text = leader.token_id_text.clone();
        let side_text = leader.side_text;
        let price_text = leader.price.to_string();
        let size_text = leader.size.to_string();
        let follow_price_text = follow_price.to_string();
        let follow_size_text = follow_size.to_string();
        let task = FollowTask {
            seen_key: seen_key.clone(),
            source_label: source_label.to_string(),
            leader,
            follow_price,
            follow_size,
            taker_fee,
            ws_recv_at_ms,
            enqueued_at_ms: now_ms,
        };

        match commit_pending_outcome(
            state,
            follow_tx,
            seen_key,
            recent_key,
            now_ms,
            PendingOutcome::Queue(task),
        )? {
            CommitResult::Duplicate | CommitResult::Skipped => {}
            CommitResult::Queued => {
                println!(
                    "{}",
                    json!({
                        "type":"follow_leader_hit","source":source_label,"tx_hash":pending_hash,
                        "token_id":token_id_text,"side":side_text,"price":price_text,"size":size_text,
                        "follow_price":follow_price_text,"follow_size":follow_size_text,
                        "queued_at_ms":now_ms,"ws_recv_at_ms":ws_recv_at_ms,"parse_latency_ms":parse_latency_ms,
                    })
                );
            }
            CommitResult::QueueFull(task) => {
                eprintln!(
                    "{}",
                    json!({
                        "type":"follow_drop","reason":"queue_full","source":source_label,
                        "tx_hash":task.seen_key.tx_hash.clone(),"token_id":task.leader.token_id_text.clone(),
                        "side":task.leader.side_text,"dropped_at_ms":now_ms,"parse_latency_ms":parse_latency_ms,
                    })
                );
                spawn_follow_trade_insert(
                    follow_trade_from_task(
                        &task,
                        config,
                        "failed",
                        Some("queue_full"),
                        None,
                        None,
                        Some("跟单队列已满，未发起下单".to_owned()),
                        json!({"event":"follow_drop","reason":"queue_full"}),
                    ),
                    user_id,
                );
            }
        }
    }

    Ok(())
}

/// 真正执行 build -> sign -> post_order 这条下单链路。
async fn maybe_follow_order<S: Signer>(
    task: &FollowTask,
    config: &Config,
    client: &ClobClient<Authenticated<Normal>>,
    signer: &S,
    user_id: u64,
) -> Result<()> {
    let dedupe_key = task.seen_key.to_string();
    let leader = &task.leader;
    let worker_start_ms = now_unix_millis()?;
    let queue_wait_ms = worker_start_ms.saturating_sub(task.enqueued_at_ms);
    let parse_latency_ms = task.enqueued_at_ms.saturating_sub(task.ws_recv_at_ms);
    let ws_to_order_start_ms = worker_start_ms.saturating_sub(task.ws_recv_at_ms);
    ensure!(task.follow_size > Decimal::ZERO, "跟单 size 结果为 0");

    client.set_tick_size(leader.token_id, TickSize::Hundredth);
    client.set_neg_risk(leader.token_id, false);
    client.set_fee_rate_bps(leader.token_id, config.fee_rate_bps);
    let follow_size = task.follow_size;
    let follow_price = task.follow_price;
    let buy_order_usdc = if leader.side == Side::Buy {
        Some(compute_buy_order_usdc(follow_size, follow_price, config)?)
    } else {
        None
    };
    let taker_fee = &task.taker_fee;

    let order_build_start = Instant::now();
    let order = if let Some(amount_usdc) = buy_order_usdc {
        client
            .market_order()
            .token_id(leader.token_id)
            .price(follow_price)
            .amount(Amount::usdc(amount_usdc)?)
            .side(leader.side)
            .order_type(OrderType::FOK)
            .build()
            .await?
    } else {
        client
            .limit_order()
            .token_id(leader.token_id)
            .price(follow_price)
            .size(follow_size)
            .side(leader.side)
            .order_type(OrderType::FOK)
            .build()
            .await?
    };
    let order_build_latency_ms = order_build_start.elapsed().as_millis() as u64;

    let sign_start = Instant::now();
    let signed_order = client.sign(signer, order).await?;
    let sign_latency_ms = sign_start.elapsed().as_millis() as u64;

    let post_order_start = Instant::now();
    let response = client.post_order(signed_order).await?;
    let post_order_latency_ms = post_order_start.elapsed().as_millis() as u64;
    let post_order_response_local_time_ms = now_unix_millis()?;

    println!(
        "{}",
        json!({
            "type":"follow_order_result","source":task.source_label,"dedupe_key":dedupe_key,
            "success":response.success,"order_id":response.order_id.clone(),
            "status":format!("{:?}",response.status),"error":response.error_msg.clone(),
            "token_id":leader.token_id_text,"side":leader.side_text,
            "leader_price":leader.price.to_string(),"follow_price":follow_price.to_string(),
            "price_buffer":config.price_buffer.to_string(),"price_mode":"leader_price_plus_buffer",
            "leader_size":leader.size.to_string(),"follow_size":follow_size.to_string(),
            "follow_amount_usdc":buy_order_usdc.map(|v|v.to_string()),
            "parse_latency_ms":parse_latency_ms,"queue_wait_ms":queue_wait_ms,
            "ws_to_order_start_ms":ws_to_order_start_ms,
            "order_build_latency_ms":order_build_latency_ms,"sign_latency_ms":sign_latency_ms,
            "post_order_latency_ms":post_order_latency_ms,
            "pre_post_order_local_time_ms":worker_start_ms,
            "post_order_response_local_time_ms":post_order_response_local_time_ms,
            "taker_trade_value_usdc":taker_fee.trade_value_usdc.to_string(),
            "taker_fee_usdc":taker_fee.fee_usdc.to_string(),
            "taker_fee_charge":taker_fee.charged_amount.to_string(),
            "taker_fee_charge_unit":taker_fee.charged_in.as_str(),
            "effective_taker_fee_rate_pct":taker_fee.effective_fee_rate_pct().to_string(),
            "local_time":now_local(),
        })
    );

    let status = if response.success {
        "success"
    } else {
        "failed"
    };
    let reason = if response.success {
        None
    } else {
        Some("post_order_rejected")
    };
    spawn_follow_trade_insert(
        follow_trade_from_task(
            task,
            config,
            status,
            reason,
            Some(response.order_id.clone()),
            Some(format!("{:?}", response.status)),
            response.error_msg.clone(),
            json!({
                "event":"follow_order_result",
                "making_amount":response.making_amount.to_string(),
                "taking_amount":response.taking_amount.to_string(),
                "post_order_latency_ms":post_order_latency_ms,
                "order_build_latency_ms":order_build_latency_ms,
                "sign_latency_ms":sign_latency_ms,
            }),
        ),
        user_id,
    );

    Ok(())
}

/// 构建跟单交易记录。
pub fn follow_trade_from_task(
    task: &FollowTask,
    config: &Config,
    status: &str,
    reason: Option<&str>,
    order_id: Option<String>,
    order_status: Option<String>,
    error_msg: Option<String>,
    raw_json: Value,
) -> db::FollowTradeInsert {
    db::FollowTradeInsert {
        target_user: config.target_user.to_string(),
        source: Some(task.source_label.clone()),
        tx_hash: Some(task.seen_key.tx_hash.clone()),
        dedupe_key: Some(task.seen_key.to_string()),
        token_id: Some(task.leader.token_id_text.clone()),
        side: Some(task.leader.side_text.to_owned()),
        leader_price: Some(task.leader.price.to_string()),
        follow_price: Some(task.follow_price.to_string()),
        leader_size: Some(task.leader.size.to_string()),
        follow_size: Some(task.follow_size.to_string()),
        trade_value_usdc: Some(task.taker_fee.trade_value_usdc.to_string()),
        fee_usdc: Some(task.taker_fee.fee_usdc.to_string()),
        order_id: order_id.filter(|v| !v.trim().is_empty()),
        order_status,
        wallet_id: config.execution_wallet_id.clone(),
        status: status.to_owned(),
        reason: reason.map(ToOwned::to_owned),
        error_msg: error_msg.filter(|v| !v.trim().is_empty()),
        raw_json: Some({
            let mut value = raw_json;
            if let Some(object) = value.as_object_mut() {
                object.insert(
                    "execution_wallet_id".to_owned(),
                    serde_json::Value::String(config.execution_wallet_id.clone().unwrap_or_default()),
                );
                object.insert(
                    "execution_owner_address".to_owned(),
                    serde_json::Value::String(config.execution_owner_address.clone().unwrap_or_default()),
                );
                object.insert(
                    "execution_polymarket_wallet".to_owned(),
                    serde_json::Value::String(config.execution_polymarket_wallet.clone().unwrap_or_default()),
                );
            }
            value
        }),
        local_time: Some(now_local()),
    }
}

/// 异步插入跟单交易记录（fire-and-forget）。
pub fn spawn_follow_trade_insert(record: db::FollowTradeInsert, user_id: u64) {
    tokio::spawn(async move {
        match db::insert_follow_trade(Some(user_id), &record).await {
            Ok(trade_id) => {
                if let Err(err) = crate::referral::generate_referral_commissions(trade_id).await {
                    eprintln!(
                        "{}",
                        json!({
                            "type":"referral_commission_error",
                            "trade_id":trade_id,
                            "error":err.to_string(),
                            "local_time":now_local(),
                        })
                    );
                }
            }
            Err(err) => {
                eprintln!(
                    "{}",
                    json!({
                        "type":"follow_trade_record_error","status":record.status,
                        "tx_hash":record.tx_hash,"order_id":record.order_id,
                        "error":err.to_string(),"local_time":now_local(),
                    })
                );
            }
        }
    });
}

/// 在共享去重状态里提交这笔 pending 的最终结果，避免重复入队。
fn commit_pending_outcome(
    state: &Arc<Mutex<DedupeState>>,
    follow_tx: &mpsc::Sender<FollowTask>,
    seen_key: SeenOrderKey,
    recent_key: RecentEmitKey,
    now_ms: u64,
    outcome: PendingOutcome,
) -> Result<CommitResult> {
    let mut dedupe = state.lock().expect("dedupe state mutex poisoned");
    if dedupe.seen.contains(&seen_key) || dedupe.recent_emits.contains_key(&recent_key) {
        return Ok(CommitResult::Duplicate);
    }

    match outcome {
        PendingOutcome::Skip => {
            dedupe.seen.insert(seen_key);
            dedupe.recent_emits.insert(recent_key, now_ms);
            Ok(CommitResult::Skipped)
        }
        PendingOutcome::Queue(task) => match follow_tx.try_send(task) {
            Ok(()) => {
                dedupe.seen.insert(seen_key);
                dedupe.recent_emits.insert(recent_key, now_ms);
                Ok(CommitResult::Queued)
            }
            Err(TrySendError::Full(task)) => Ok(CommitResult::QueueFull(task)),
            Err(TrySendError::Closed(task)) => bail!("跟单 worker 已关闭: {}", task.seen_key),
        },
    }
}
