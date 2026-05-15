use std::env;

use anyhow::Result;
use serde::Serialize;
use serde_json::Value;
use sqlx::mysql::{MySqlPool, MySqlPoolOptions};
use sqlx::{MySql, QueryBuilder};
use tokio::sync::OnceCell;

use crate::types::{NamedConfig, StoredWallet};

pub const DEFAULT_MYSQL_URL: &str = "mysql://user:password@127.0.0.1:3306/poly";

static POOL: OnceCell<MySqlPool> = OnceCell::const_new();

pub async fn pool() -> Result<&'static MySqlPool> {
    POOL.get_or_try_init(|| async {
        let url = env::var("MYSQL_URL").unwrap_or_else(|_| DEFAULT_MYSQL_URL.to_owned());
        let pool = MySqlPoolOptions::new()
            .max_connections(8)
            .connect(&url)
            .await?;
        ensure_schema(&pool).await?;
        Ok(pool)
    })
    .await
}

async fn ensure_schema(pool: &MySqlPool) -> Result<()> {
    ensure_referral_schema(pool).await?;
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS limebot_wallet_private_keys (
            id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
            wallet_id VARCHAR(64) NOT NULL UNIQUE,
            name VARCHAR(128) NOT NULL,
            owner_address VARCHAR(64) NOT NULL,
            polymarket_wallet VARCHAR(64) NULL,
            private_key TEXT NULL,
            wallet_type VARCHAR(32) NOT NULL,
            source VARCHAR(32) NOT NULL,
            deploy_state VARCHAR(64) NULL,
            relayer_transaction_id VARCHAR(128) NULL,
            created_at_local VARCHAR(32) NOT NULL,
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
            INDEX idx_owner_address (owner_address),
            INDEX idx_polymarket_wallet (polymarket_wallet)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
        "#,
    )
    .execute(pool)
    .await?;

    ensure_column(
        pool,
        "limebot_wallet_private_keys",
        "is_deleted",
        "ALTER TABLE limebot_wallet_private_keys ADD COLUMN is_deleted TINYINT NOT NULL DEFAULT 0",
    )
    .await?;
    ensure_column(
        pool,
        "limebot_wallet_private_keys",
        "deleted_at",
        "ALTER TABLE limebot_wallet_private_keys ADD COLUMN deleted_at DATETIME NULL",
    )
    .await?;
    ensure_column(
        pool,
        "limebot_wallet_private_keys",
        "signature_type",
        "ALTER TABLE limebot_wallet_private_keys ADD COLUMN signature_type TINYINT UNSIGNED NULL",
    )
    .await?;
    sqlx::query("ALTER TABLE limebot_wallet_private_keys MODIFY COLUMN signature_type TINYINT UNSIGNED NULL")
        .execute(pool)
        .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS limebot_simple_configs (
            id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
            config_key VARCHAR(64) NOT NULL UNIQUE,
            target_user VARCHAR(64) NULL,
            config_json JSON NOT NULL,
            status VARCHAR(32) NOT NULL DEFAULT 'saved',
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
            INDEX idx_target_user (target_user)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS limebot_pro_configs (
            id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
            config_key VARCHAR(64) NOT NULL UNIQUE,
            target_user VARCHAR(64) NULL,
            config_json JSON NOT NULL,
            status VARCHAR(32) NOT NULL DEFAULT 'saved',
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
            INDEX idx_target_user (target_user)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS limebot_wallet_follow_configs (
            id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
            user_id BIGINT UNSIGNED NOT NULL,
            wallet_id VARCHAR(64) NOT NULL UNIQUE,
            target_user VARCHAR(64) NOT NULL,
            config_json JSON NOT NULL,
            status VARCHAR(32) NOT NULL DEFAULT 'stopped',
            started_at_local VARCHAR(32) NULL,
            stopped_at_local VARCHAR(32) NULL,
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
            INDEX idx_user_id (user_id),
            INDEX idx_target_user (target_user),
            INDEX idx_status (status)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS limebot_named_configs (
            id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
            user_id BIGINT UNSIGNED NOT NULL,
            name VARCHAR(128) NOT NULL,
            config_type VARCHAR(32) NOT NULL,
            config_json JSON NOT NULL,
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
            INDEX idx_user_id (user_id)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
        "#,
    )
    .execute(pool)
    .await?;
    ensure_column(
        pool,
        "limebot_named_configs",
        "user_id",
        "ALTER TABLE limebot_named_configs ADD COLUMN user_id BIGINT UNSIGNED NULL",
    )
    .await?;
    ensure_column(
        pool,
        "limebot_named_configs",
        "is_deleted",
        "ALTER TABLE limebot_named_configs ADD COLUMN is_deleted TINYINT NOT NULL DEFAULT 0",
    )
    .await?;
    ensure_column(
        pool,
        "limebot_named_configs",
        "deleted_at",
        "ALTER TABLE limebot_named_configs ADD COLUMN deleted_at DATETIME NULL",
    )
    .await?;
    ensure_column(
        pool,
        "limebot_named_configs",
        "scope",
        "ALTER TABLE limebot_named_configs ADD COLUMN scope VARCHAR(32) NOT NULL DEFAULT 'profile'",
    )
    .await?;
    ensure_column(
        pool,
        "limebot_named_configs",
        "target_user",
        "ALTER TABLE limebot_named_configs ADD COLUMN target_user VARCHAR(64) NULL",
    )
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS limebot_follow_trades (
            id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
            user_id BIGINT UNSIGNED NOT NULL,
            target_user VARCHAR(64) NOT NULL,
            source VARCHAR(128) NULL,
            tx_hash VARCHAR(128) NULL,
            dedupe_key VARCHAR(255) NULL,
            token_id VARCHAR(128) NULL,
            side VARCHAR(16) NULL,
            leader_price VARCHAR(32) NULL,
            follow_price VARCHAR(32) NULL,
            leader_size VARCHAR(32) NULL,
            follow_size VARCHAR(32) NULL,
            trade_value_usdc VARCHAR(32) NULL,
            fee_usdc VARCHAR(32) NULL,
            order_id VARCHAR(128) NULL,
            order_status VARCHAR(64) NULL,
            wallet_id VARCHAR(64) NULL,
            status VARCHAR(32) NOT NULL,
            reason VARCHAR(128) NULL,
            error_msg TEXT NULL,
            raw_json JSON NULL,
            local_time VARCHAR(32) NULL,
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            INDEX idx_user_id (user_id),
            INDEX idx_target_user (target_user),
            INDEX idx_status (status),
            INDEX idx_created_at (created_at),
            INDEX idx_tx_hash (tx_hash),
            INDEX idx_order_id (order_id)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS limebot_follow_tasks (
            id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
            user_id BIGINT UNSIGNED NOT NULL,
            task_id VARCHAR(64) NOT NULL UNIQUE,
            name VARCHAR(128) NOT NULL,
            task_type VARCHAR(16) NOT NULL DEFAULT 'normal',
            target_user VARCHAR(64) NOT NULL,
            amount_mode VARCHAR(16) NOT NULL DEFAULT 'ratio',
            fixed_amount VARCHAR(32) NOT NULL DEFAULT '10',
            copy_ratio VARCHAR(32) NOT NULL DEFAULT '50',
            slippage_pct VARCHAR(32) NOT NULL DEFAULT '10',
            wallet_id VARCHAR(64) NULL,
            config_json JSON NOT NULL,
            status VARCHAR(32) NOT NULL DEFAULT 'stopped',
            trade_count BIGINT UNSIGNED NOT NULL DEFAULT 0,
            started_at_local VARCHAR(32) NULL,
            stopped_at_local VARCHAR(32) NULL,
            is_deleted TINYINT NOT NULL DEFAULT 0,
            deleted_at DATETIME NULL,
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
            INDEX idx_user_id (user_id),
            INDEX idx_task_type (task_type),
            INDEX idx_target_user (target_user),
            INDEX idx_status (status),
            INDEX idx_is_deleted (is_deleted)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
        "#,
    )
    .execute(pool)
    .await?;

    // --- Ensure user_id column exists for legacy tables ---
    ensure_column(pool, "limebot_wallet_private_keys", "user_id", "ALTER TABLE limebot_wallet_private_keys ADD COLUMN user_id BIGINT UNSIGNED NOT NULL DEFAULT 0").await?;
    ensure_column(pool, "limebot_wallet_follow_configs", "user_id", "ALTER TABLE limebot_wallet_follow_configs ADD COLUMN user_id BIGINT UNSIGNED NOT NULL DEFAULT 0").await?;
    ensure_column(
        pool,
        "limebot_follow_trades",
        "user_id",
        "ALTER TABLE limebot_follow_trades ADD COLUMN user_id BIGINT UNSIGNED NOT NULL DEFAULT 0",
    )
    .await?;
    ensure_column(
        pool,
        "limebot_follow_tasks",
        "user_id",
        "ALTER TABLE limebot_follow_tasks ADD COLUMN user_id BIGINT UNSIGNED NOT NULL DEFAULT 0",
    )
    .await?;

    // --- Ensure wallet_id column exists (specifically for the error seen in screenshot) ---
    ensure_column(
        pool,
        "limebot_follow_tasks",
        "wallet_id",
        "ALTER TABLE limebot_follow_tasks ADD COLUMN wallet_id VARCHAR(64) NULL",
    )
    .await?;
    ensure_column(
        pool,
        "limebot_follow_trades",
        "wallet_id",
        "ALTER TABLE limebot_follow_trades ADD COLUMN wallet_id VARCHAR(64) NULL",
    )
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS limebot_telegram_login_sessions (
            id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
            nonce VARCHAR(64) NOT NULL UNIQUE,
            login_token VARCHAR(64) NULL UNIQUE,
            telegram_id BIGINT NULL,
            status VARCHAR(32) NOT NULL DEFAULT 'pending',
            referral_code VARCHAR(64) NULL,
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            expires_at DATETIME NOT NULL
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
        "#,
    )
    .execute(pool)
    .await?;
    ensure_column(pool, "limebot_telegram_login_sessions", "referral_code", "ALTER TABLE limebot_telegram_login_sessions ADD COLUMN referral_code VARCHAR(64) NULL").await?;

    Ok(())
}

async fn ensure_column(pool: &MySqlPool, table: &str, column: &str, alter_sql: &str) -> Result<()> {
    let exists = sqlx::query_scalar::<_, i64>(
        r#"
        SELECT COUNT(*)
        FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE()
          AND TABLE_NAME = ?
          AND COLUMN_NAME = ?
        "#,
    )
    .bind(table)
    .bind(column)
    .fetch_one(pool)
    .await?;

    if exists == 0 {
        sqlx::query(alter_sql).execute(pool).await?;
    }

    Ok(())
}

pub async fn list_wallets(user_id: u64) -> Result<Vec<StoredWallet>> {
    let pool = pool().await?;
    let rows = sqlx::query_as::<_, WalletRow>(
        r#"
            SELECT
                wallet_id,
                name,
                owner_address,
                polymarket_wallet,
                private_key,
                CAST(signature_type AS UNSIGNED) AS signature_type,
                wallet_type,
                source,
                deploy_state,
                relayer_transaction_id,
                created_at_local
            FROM limebot_wallet_private_keys
            WHERE is_deleted = 0 AND user_id = ?
            ORDER BY id DESC
            "#,
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    Ok(rows.into_iter().map(Into::into).collect())
}

pub async fn insert_wallet(user_id: u64, wallet: &StoredWallet) -> Result<()> {
    let pool = pool().await?;
    sqlx::query(
        r#"
        INSERT INTO limebot_wallet_private_keys (
            wallet_id,
            user_id,
            name,
            owner_address,
            polymarket_wallet,
            private_key,
            signature_type,
            wallet_type,
            source,
            deploy_state,
            relayer_transaction_id,
            created_at_local
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        ON DUPLICATE KEY UPDATE
            user_id = VALUES(user_id),
            name = VALUES(name),
            owner_address = VALUES(owner_address),
            polymarket_wallet = VALUES(polymarket_wallet),
            private_key = VALUES(private_key),
            signature_type = VALUES(signature_type),
            wallet_type = VALUES(wallet_type),
            source = VALUES(source),
            deploy_state = VALUES(deploy_state),
            relayer_transaction_id = VALUES(relayer_transaction_id),
            created_at_local = VALUES(created_at_local)
        "#,
    )
    .bind(&wallet.id)
    .bind(user_id)
    .bind(&wallet.name)
    .bind(&wallet.owner_address)
    .bind(&wallet.polymarket_wallet)
    .bind(&wallet.private_key)
    .bind(wallet.signature_type)
    .bind(&wallet.wallet_type)
    .bind(&wallet.source)
    .bind(&wallet.deploy_state)
    .bind(&wallet.relayer_transaction_id)
    .bind(&wallet.created_at_local)
    .execute(pool)
    .await?;

    Ok(())
}

pub async fn update_wallet_polymarket_wallet(
    user_id: u64,
    wallet_id: &str,
    polymarket_wallet: &str,
    signature_type: u8,
    deploy_state: &str,
) -> Result<()> {
    let pool = pool().await?;
    sqlx::query(
        r#"
        UPDATE limebot_wallet_private_keys
        SET polymarket_wallet = ?,
            signature_type = ?,
            deploy_state = ?,
            updated_at = CURRENT_TIMESTAMP
        WHERE user_id = ?
          AND wallet_id = ?
          AND is_deleted = 0
        "#,
    )
    .bind(polymarket_wallet)
    .bind(signature_type)
    .bind(deploy_state)
    .bind(user_id)
    .bind(wallet_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn delete_wallet(user_id: u64, id: &str) -> Result<bool> {
    let pool = pool().await?;
    let result = sqlx::query(
        r#"
        UPDATE limebot_wallet_private_keys
        SET is_deleted = 1,
            deleted_at = NOW()
        WHERE wallet_id = ?
          AND user_id = ?
          AND is_deleted = 0
        "#,
    )
    .bind(id)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn save_simple_config(
    config_key: &str,
    target_user: Option<&str>,
    payload: &Value,
    status: &str,
) -> Result<()> {
    let pool = pool().await?;
    sqlx::query(
        r#"
        INSERT INTO limebot_simple_configs (config_key, target_user, config_json, status)
        VALUES (?, ?, ?, ?)
        ON DUPLICATE KEY UPDATE
            target_user = VALUES(target_user),
            config_json = VALUES(config_json),
            status = VALUES(status)
        "#,
    )
    .bind(config_key)
    .bind(target_user)
    .bind(payload.to_string())
    .bind(status)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn load_simple_config(config_key: &str) -> Result<Option<Value>> {
    let pool = pool().await?;
    let row = sqlx::query_scalar::<_, Value>(
        "SELECT config_json FROM limebot_simple_configs WHERE config_key = ? LIMIT 1",
    )
    .bind(config_key)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn save_pro_config(
    config_key: &str,
    target_user: Option<&str>,
    payload: &Value,
    status: &str,
) -> Result<()> {
    let pool = pool().await?;
    sqlx::query(
        r#"
        INSERT INTO limebot_pro_configs (config_key, target_user, config_json, status)
        VALUES (?, ?, ?, ?)
        ON DUPLICATE KEY UPDATE
            target_user = VALUES(target_user),
            config_json = VALUES(config_json),
            status = VALUES(status)
        "#,
    )
    .bind(config_key)
    .bind(target_user)
    .bind(payload.to_string())
    .bind(status)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn load_pro_config(config_key: &str) -> Result<Option<Value>> {
    let pool = pool().await?;
    let row = sqlx::query_scalar::<_, Value>(
        "SELECT config_json FROM limebot_pro_configs WHERE config_key = ? LIMIT 1",
    )
    .bind(config_key)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn save_wallet_follow_config(
    user_id: u64,
    wallet_id: &str,
    target_user: &str,
    config: &serde_json::Value,
    status: &str,
    started_at_local: Option<&str>,
    stopped_at_local: Option<&str>,
) -> Result<()> {
    let pool = pool().await?;
    sqlx::query(
        r#"
        INSERT INTO limebot_wallet_follow_configs (
            wallet_id,
            user_id,
            target_user,
            config_json,
            status,
            started_at_local,
            stopped_at_local
        ) VALUES (?, ?, ?, ?, ?, ?, ?)
        ON DUPLICATE KEY UPDATE
            user_id = VALUES(user_id),
            target_user = VALUES(target_user),
            config_json = VALUES(config_json),
            status = VALUES(status),
            started_at_local = COALESCE(VALUES(started_at_local), started_at_local),
            stopped_at_local = COALESCE(VALUES(stopped_at_local), stopped_at_local),
            updated_at = CURRENT_TIMESTAMP
        "#,
    )
    .bind(wallet_id)
    .bind(user_id)
    .bind(target_user)
    .bind(config.to_string())
    .bind(status)
    .bind(started_at_local)
    .bind(stopped_at_local)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn wallet_by_id(user_id: u64, wallet_id: &str) -> Result<Option<StoredWallet>> {
    let pool = pool().await?;
    let row = sqlx::query_as::<_, WalletRow>(
        r#"
        SELECT
            wallet_id,
            name,
            owner_address,
            polymarket_wallet,
            private_key,
            CAST(signature_type AS UNSIGNED) AS signature_type,
            wallet_type,
            source,
            deploy_state,
            relayer_transaction_id,
            created_at_local
        FROM limebot_wallet_private_keys
        WHERE wallet_id = ?
          AND user_id = ?
          AND is_deleted = 0
        LIMIT 1
        "#,
    )
    .bind(wallet_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(Into::into))
}

/// 插入一条跟单流水，并返回自增 ID，供返佣引擎按交易 ID 去重结算。
pub async fn insert_follow_trade(user_id: Option<u64>, record: &FollowTradeInsert) -> Result<u64> {
    let pool = pool().await?;
    let result = sqlx::query(
        r#"
        INSERT INTO limebot_follow_trades (
            user_id,
            target_user,
            source,
            tx_hash,
            dedupe_key,
            token_id,
            side,
            leader_price,
            follow_price,
            leader_size,
            follow_size,
            trade_value_usdc,
            fee_usdc,
            order_id,
            order_status,
            wallet_id,
            status,
            reason,
            error_msg,
            raw_json,
            local_time
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(user_id)
    .bind(&record.target_user)
    .bind(&record.source)
    .bind(&record.tx_hash)
    .bind(&record.dedupe_key)
    .bind(&record.token_id)
    .bind(&record.side)
    .bind(&record.leader_price)
    .bind(&record.follow_price)
    .bind(&record.leader_size)
    .bind(&record.follow_size)
    .bind(&record.trade_value_usdc)
    .bind(&record.fee_usdc)
    .bind(&record.order_id)
    .bind(&record.order_status)
    .bind(&record.wallet_id)
    .bind(&record.status)
    .bind(&record.reason)
    .bind(&record.error_msg)
    .bind(record.raw_json.as_ref().map(Value::to_string))
    .bind(&record.local_time)
    .execute(pool)
    .await?;
    Ok(result.last_insert_id())
}

pub async fn list_follow_trades(user_id: u64, limit: u32) -> Result<Vec<FollowTradeRecord>> {
    let pool = pool().await?;
    let rows = sqlx::query_as::<_, FollowTradeRecord>(
        r#"
        SELECT
            id,
            user_id,
            target_user,
            source,
            tx_hash,
            dedupe_key,
            token_id,
            side,
            leader_price,
            follow_price,
            leader_size,
            follow_size,
            trade_value_usdc,
            fee_usdc,
            order_id,
            order_status,
            wallet_id,
            status,
            reason,
            error_msg,
            local_time,
            DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s') AS created_at
        FROM limebot_follow_trades
        WHERE user_id = ?
        ORDER BY id DESC
        LIMIT ?
        "#,
    )
    .bind(user_id)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn list_follow_tasks(user_id: u64) -> Result<Vec<FollowTaskRecord>> {
    let pool = pool().await?;
    let rows = sqlx::query_as::<_, FollowTaskRecord>(
        r#"
        SELECT
            task_id,
            name,
            task_type,
            target_user,
            amount_mode,
            fixed_amount,
            copy_ratio,
            slippage_pct,
            wallet_id,
            config_json,
            status,
            CAST(GREATEST(
                trade_count,
                (
                    SELECT COUNT(*)
                    FROM limebot_follow_trades trades
                    WHERE LOWER(trades.target_user) = LOWER(limebot_follow_tasks.target_user)
                      AND trades.user_id = limebot_follow_tasks.user_id
                )
            ) AS UNSIGNED) AS trade_count,
            started_at_local,
            stopped_at_local,
            DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s') AS created_at,
            DATE_FORMAT(updated_at, '%Y-%m-%d %H:%i:%s') AS updated_at
        FROM limebot_follow_tasks
        WHERE is_deleted = 0
          AND user_id = ?
        ORDER BY id DESC
        "#,
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn follow_task_by_id(user_id: u64, task_id: &str) -> Result<Option<FollowTaskRecord>> {
    let pool = pool().await?;
    let row = sqlx::query_as::<_, FollowTaskRecord>(
        r#"
        SELECT
            task_id,
            name,
            task_type,
            target_user,
            amount_mode,
            fixed_amount,
            copy_ratio,
            slippage_pct,
            wallet_id,
            config_json,
            status,
            CAST(GREATEST(
                trade_count,
                (
                    SELECT COUNT(*)
                    FROM limebot_follow_trades trades
                    WHERE LOWER(trades.target_user) = LOWER(limebot_follow_tasks.target_user)
                      AND trades.user_id = limebot_follow_tasks.user_id
                )
            ) AS UNSIGNED) AS trade_count,
            started_at_local,
            stopped_at_local,
            DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s') AS created_at,
            DATE_FORMAT(updated_at, '%Y-%m-%d %H:%i:%s') AS updated_at
        FROM limebot_follow_tasks
        WHERE task_id = ?
          AND user_id = ?
          AND is_deleted = 0
        LIMIT 1
        "#,
    )
    .bind(task_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn insert_follow_task(user_id: u64, task: &FollowTaskDraft) -> Result<()> {
    let pool = pool().await?;
    sqlx::query(
        r#"
        INSERT INTO limebot_follow_tasks (
            task_id,
            user_id,
            name,
            task_type,
            target_user,
            amount_mode,
            fixed_amount,
            copy_ratio,
            slippage_pct,
            wallet_id,
            config_json,
            status,
            is_deleted,
            deleted_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, NULL)
        "#,
    )
    .bind(&task.task_id)
    .bind(user_id)
    .bind(&task.name)
    .bind(&task.task_type)
    .bind(&task.target_user)
    .bind(&task.amount_mode)
    .bind(&task.fixed_amount)
    .bind(&task.copy_ratio)
    .bind(&task.slippage_pct)
    .bind(&task.wallet_id)
    .bind(task.config_json.to_string())
    .bind(&task.status)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn update_follow_task(
    user_id: u64,
    task_id: &str,
    task: &FollowTaskDraft,
) -> Result<bool> {
    let pool = pool().await?;
    let result = sqlx::query(
        r#"
        UPDATE limebot_follow_tasks
        SET name = ?,
            task_type = ?,
            target_user = ?,
            amount_mode = ?,
            fixed_amount = ?,
            copy_ratio = ?,
            slippage_pct = ?,
            wallet_id = ?,
            config_json = ?,
            status = ?,
            is_deleted = 0,
            deleted_at = NULL
        WHERE task_id = ?
          AND user_id = ?
          AND is_deleted = 0
        "#,
    )
    .bind(&task.name)
    .bind(&task.task_type)
    .bind(&task.target_user)
    .bind(&task.amount_mode)
    .bind(&task.fixed_amount)
    .bind(&task.copy_ratio)
    .bind(&task.slippage_pct)
    .bind(&task.wallet_id)
    .bind(task.config_json.to_string())
    .bind(&task.status)
    .bind(task_id)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn delete_follow_task(user_id: u64, task_id: &str) -> Result<bool> {
    let pool = pool().await?;
    let result = sqlx::query(
        r#"
        UPDATE limebot_follow_tasks
        SET is_deleted = 1,
            status = 'deleted',
            deleted_at = NOW()
        WHERE task_id = ?
          AND user_id = ?
          AND is_deleted = 0
        "#,
    )
    .bind(task_id)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn set_follow_task_status(
    user_id: u64,
    task_id: &str,
    status: &str,
    started_at_local: Option<&str>,
    stopped_at_local: Option<&str>,
) -> Result<bool> {
    let pool = pool().await?;
    let result = sqlx::query(
        r#"
        UPDATE limebot_follow_tasks
        SET status = ?,
            started_at_local = COALESCE(?, started_at_local),
            stopped_at_local = COALESCE(?, stopped_at_local)
        WHERE task_id = ?
          AND user_id = ?
          AND is_deleted = 0
        "#,
    )
    .bind(status)
    .bind(started_at_local)
    .bind(stopped_at_local)
    .bind(task_id)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn stop_all_follow_tasks(user_id: u64, stopped_at_local: &str) -> Result<u64> {
    let pool = pool().await?;
    let result = sqlx::query(
        r#"
        UPDATE limebot_follow_tasks
        SET status = 'stopped',
            stopped_at_local = COALESCE(?, stopped_at_local)
        WHERE status = 'running'
          AND user_id = ?
          AND is_deleted = 0
        "#,
    )
    .bind(stopped_at_local)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

#[derive(Debug, Clone)]
pub struct FollowTradeInsert {
    pub target_user: String,
    pub source: Option<String>,
    pub tx_hash: Option<String>,
    pub dedupe_key: Option<String>,
    pub token_id: Option<String>,
    pub side: Option<String>,
    pub leader_price: Option<String>,
    pub follow_price: Option<String>,
    pub leader_size: Option<String>,
    pub follow_size: Option<String>,
    pub trade_value_usdc: Option<String>,
    pub fee_usdc: Option<String>,
    pub order_id: Option<String>,
    pub order_status: Option<String>,
    pub wallet_id: Option<String>,
    pub status: String,
    pub reason: Option<String>,
    pub error_msg: Option<String>,
    pub raw_json: Option<Value>,
    pub local_time: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct FollowTradeRecord {
    pub id: u64,
    pub user_id: u64,
    pub target_user: String,
    pub source: Option<String>,
    pub tx_hash: Option<String>,
    pub dedupe_key: Option<String>,
    pub token_id: Option<String>,
    pub side: Option<String>,
    pub leader_price: Option<String>,
    pub follow_price: Option<String>,
    pub leader_size: Option<String>,
    pub follow_size: Option<String>,
    pub trade_value_usdc: Option<String>,
    pub fee_usdc: Option<String>,
    pub order_id: Option<String>,
    pub order_status: Option<String>,
    pub wallet_id: Option<String>,
    pub status: String,
    pub reason: Option<String>,
    pub error_msg: Option<String>,
    pub local_time: Option<String>,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone)]
pub struct FollowTaskDraft {
    pub task_id: String,
    pub name: String,
    pub task_type: String,
    pub target_user: String,
    pub amount_mode: String,
    pub fixed_amount: String,
    pub copy_ratio: String,
    pub slippage_pct: String,
    pub wallet_id: Option<String>,
    pub config_json: Value,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct FollowTaskRecord {
    pub task_id: String,
    pub name: String,
    pub task_type: String,
    pub target_user: String,
    pub amount_mode: String,
    pub fixed_amount: String,
    pub copy_ratio: String,
    pub slippage_pct: String,
    pub wallet_id: Option<String>,
    pub config_json: Value,
    pub status: String,
    pub trade_count: u64,
    pub started_at_local: Option<String>,
    pub stopped_at_local: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
struct WalletRow {
    wallet_id: String,
    name: String,
    owner_address: String,
    polymarket_wallet: Option<String>,
    private_key: Option<String>,
    signature_type: Option<u8>,
    wallet_type: String,
    source: String,
    deploy_state: Option<String>,
    relayer_transaction_id: Option<String>,
    created_at_local: String,
}

impl From<WalletRow> for StoredWallet {
    fn from(row: WalletRow) -> Self {
        Self {
            id: row.wallet_id,
            name: row.name,
            owner_address: row.owner_address,
            polymarket_wallet: row.polymarket_wallet,
            private_key: row.private_key,
            signature_type: row.signature_type,
            wallet_type: row.wallet_type,
            source: row.source,
            deploy_state: row.deploy_state,
            relayer_transaction_id: row.relayer_transaction_id,
            created_at_local: row.created_at_local,
        }
    }
}

// ═══════════════════════════════════════════════════════════════════
// 返佣系统 — 数据库层
// ═══════════════════════════════════════════════════════════════════

pub async fn ensure_referral_schema(pool: &MySqlPool) -> Result<()> {
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS limebot_users (
            id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
            telegram_id BIGINT NULL UNIQUE,
            telegram_username VARCHAR(128) NULL,
            first_name VARCHAR(128) NULL,
            last_name VARCHAR(128) NULL,
            photo_url VARCHAR(512) NULL,
            display_name VARCHAR(128) NOT NULL,
            email VARCHAR(191) NULL UNIQUE,
            email_verified_at DATETIME NULL,
            wallet_address VARCHAR(64) NULL,
            owner_address VARCHAR(64) NULL,
            deposit_wallet_address VARCHAR(64) NULL,
            referral_code VARCHAR(32) NOT NULL UNIQUE,
            referred_by BIGINT UNSIGNED NULL,
            referral_bound_at DATETIME NULL,
            is_admin TINYINT NOT NULL DEFAULT 0,
            status VARCHAR(32) NOT NULL DEFAULT 'active',
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
            last_login_at DATETIME NULL,
            INDEX idx_referred_by (referred_by),
            INDEX idx_wallet (wallet_address)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
    "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS limebot_user_auth_accounts (
            id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
            user_id BIGINT UNSIGNED NOT NULL,
            provider VARCHAR(32) NOT NULL,
            provider_user_id VARCHAR(191) NOT NULL,
            provider_email VARCHAR(191) NULL,
            verified_at DATETIME NULL,
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
            UNIQUE KEY uniq_provider_user (provider, provider_user_id),
            INDEX idx_auth_user (user_id),
            INDEX idx_auth_email (provider_email)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
    "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS limebot_email_verification_codes (
            id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
            email VARCHAR(191) NOT NULL,
            purpose VARCHAR(32) NOT NULL,
            code_hash VARCHAR(128) NOT NULL,
            invite_code VARCHAR(32) NULL,
            expires_at DATETIME NOT NULL,
            consumed_at DATETIME NULL,
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            INDEX idx_email_purpose (email, purpose),
            INDEX idx_email_expires (email, expires_at)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
    "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS limebot_wallet_login_nonces (
            id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
            provider VARCHAR(32) NOT NULL,
            address VARCHAR(191) NOT NULL,
            nonce VARCHAR(64) NOT NULL UNIQUE,
            mode VARCHAR(32) NOT NULL DEFAULT 'login',
            invite_code VARCHAR(32) NULL,
            expires_at DATETIME NOT NULL,
            consumed_at DATETIME NULL,
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            INDEX idx_wallet_nonce_lookup (provider, address, nonce, expires_at),
            INDEX idx_wallet_nonce_status (consumed_at, expires_at)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
    "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS limebot_saved_addresses (
            id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
            user_id BIGINT UNSIGNED NOT NULL,
            address VARCHAR(64) NOT NULL,
            label VARCHAR(128) NOT NULL,
            notes VARCHAR(512) NULL,
            source VARCHAR(64) NULL,
            is_deleted TINYINT NOT NULL DEFAULT 0,
            deleted_at DATETIME NULL,
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
            UNIQUE KEY uniq_user_address (user_id, address),
            INDEX idx_saved_user (user_id, is_deleted)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
    "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS limebot_referral_commissions (
            id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
            inviter_user_id BIGINT UNSIGNED NOT NULL,
            referred_user_id BIGINT UNSIGNED NOT NULL,
            source_trade_id BIGINT UNSIGNED NOT NULL,
            level INT UNSIGNED NOT NULL,
            trade_value_usdc DECIMAL(20,6) NOT NULL,
            platform_fee_usdc DECIMAL(20,6) NOT NULL,
            commission_rate DECIMAL(10,6) NOT NULL,
            commission_usdc DECIMAL(20,6) NOT NULL,
            status VARCHAR(32) NOT NULL DEFAULT 'available',
            withdrawal_id BIGINT UNSIGNED NULL,
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE KEY uniq_trade_level (source_trade_id, level, inviter_user_id),
            INDEX idx_inviter (inviter_user_id, status),
            INDEX idx_referred (referred_user_id),
            INDEX idx_withdrawal (withdrawal_id)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
    "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS limebot_platform_fees (
            id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
            user_id BIGINT UNSIGNED NOT NULL,
            source_trade_id BIGINT UNSIGNED NOT NULL,
            trade_value_usdc DECIMAL(20,6) NOT NULL,
            fee_rate DECIMAL(10,6) NOT NULL DEFAULT 0.010000,
            fee_usdc DECIMAL(20,6) NOT NULL,
            status VARCHAR(32) NOT NULL DEFAULT 'recorded',
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE KEY uniq_platform_fee_trade (source_trade_id),
            INDEX idx_platform_fee_user (user_id),
            INDEX idx_platform_fee_status (status)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
    "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS limebot_referral_withdrawals (
            id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
            user_id BIGINT UNSIGNED NOT NULL,
            amount_usdc DECIMAL(20,6) NOT NULL,
            payout_address VARCHAR(128) NOT NULL,
            chain VARCHAR(32) NOT NULL DEFAULT 'polygon',
            status VARCHAR(32) NOT NULL DEFAULT 'pending',
            tx_hash VARCHAR(128) NULL,
            reject_reason VARCHAR(512) NULL,
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            completed_at DATETIME NULL,
            INDEX idx_user (user_id, status)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
    "#,
    )
    .execute(pool)
    .await?;

    // Add user_id column to follow_trades if missing
    let _ =
        sqlx::query("ALTER TABLE limebot_follow_trades ADD COLUMN user_id BIGINT UNSIGNED NULL")
            .execute(pool)
            .await;

    // Add columns to existing limebot_users safely
    ensure_column(
        pool,
        "limebot_users",
        "telegram_username",
        "ALTER TABLE limebot_users ADD COLUMN telegram_username VARCHAR(128) NULL",
    )
    .await?;
    ensure_column(
        pool,
        "limebot_users",
        "first_name",
        "ALTER TABLE limebot_users ADD COLUMN first_name VARCHAR(128) NULL",
    )
    .await?;
    ensure_column(
        pool,
        "limebot_users",
        "last_name",
        "ALTER TABLE limebot_users ADD COLUMN last_name VARCHAR(128) NULL",
    )
    .await?;
    ensure_column(
        pool,
        "limebot_users",
        "photo_url",
        "ALTER TABLE limebot_users ADD COLUMN photo_url VARCHAR(512) NULL",
    )
    .await?;
    ensure_column(
        pool,
        "limebot_users",
        "email",
        "ALTER TABLE limebot_users ADD COLUMN email VARCHAR(191) NULL UNIQUE",
    )
    .await?;
    ensure_column(
        pool,
        "limebot_users",
        "email_verified_at",
        "ALTER TABLE limebot_users ADD COLUMN email_verified_at DATETIME NULL",
    )
    .await?;
    ensure_column(
        pool,
        "limebot_users",
        "owner_address",
        "ALTER TABLE limebot_users ADD COLUMN owner_address VARCHAR(64) NULL",
    )
    .await?;
    ensure_column(
        pool,
        "limebot_users",
        "deposit_wallet_address",
        "ALTER TABLE limebot_users ADD COLUMN deposit_wallet_address VARCHAR(64) NULL",
    )
    .await?;
    ensure_column(
        pool,
        "limebot_users",
        "is_admin",
        "ALTER TABLE limebot_users ADD COLUMN is_admin TINYINT NOT NULL DEFAULT 0",
    )
    .await?;
    ensure_column(
        pool,
        "limebot_users",
        "status",
        "ALTER TABLE limebot_users ADD COLUMN status VARCHAR(32) NOT NULL DEFAULT 'active'",
    )
    .await?;
    ensure_column(pool, "limebot_users", "updated_at", "ALTER TABLE limebot_users ADD COLUMN updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP").await?;
    ensure_column(
        pool,
        "limebot_users",
        "last_login_at",
        "ALTER TABLE limebot_users ADD COLUMN last_login_at DATETIME NULL",
    )
    .await?;
    // 邮箱注册用户需要允许 telegram_id 为空。
    let _ = sqlx::query("ALTER TABLE limebot_users MODIFY COLUMN telegram_id BIGINT NULL")
        .execute(pool)
        .await;

    ensure_column(
        pool,
        "limebot_wallet_private_keys",
        "user_id",
        "ALTER TABLE limebot_wallet_private_keys ADD COLUMN user_id BIGINT UNSIGNED NULL",
    )
    .await?;
    ensure_column(
        pool,
        "limebot_follow_tasks",
        "user_id",
        "ALTER TABLE limebot_follow_tasks ADD COLUMN user_id BIGINT UNSIGNED NULL",
    )
    .await?;
    ensure_column(
        pool,
        "limebot_wallet_follow_configs",
        "user_id",
        "ALTER TABLE limebot_wallet_follow_configs ADD COLUMN user_id BIGINT UNSIGNED NULL",
    )
    .await?;

    Ok(())
}

// ── User types ──

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferralUser {
    pub id: u64,
    pub telegram_id: Option<i64>,
    pub display_name: String,
    pub email: Option<String>,
    pub wallet_address: Option<String>,
    pub referral_code: String,
    pub referred_by: Option<u64>,
}

#[derive(Debug, sqlx::FromRow)]
struct ReferralUserRow {
    id: u64,
    telegram_id: Option<i64>,
    display_name: String,
    email: Option<String>,
    wallet_address: Option<String>,
    referral_code: String,
    referred_by: Option<u64>,
}

impl From<ReferralUserRow> for ReferralUser {
    fn from(r: ReferralUserRow) -> Self {
        Self {
            id: r.id,
            telegram_id: r.telegram_id,
            display_name: r.display_name,
            email: r.email,
            wallet_address: r.wallet_address,
            referral_code: r.referral_code,
            referred_by: r.referred_by,
        }
    }
}

const USER_COLS: &str =
    "id, telegram_id, display_name, email, wallet_address, referral_code, referred_by";

pub async fn referral_user_by_id(uid: u64) -> Result<Option<ReferralUser>> {
    let pool = pool().await?;
    let r = sqlx::query_as::<_, ReferralUserRow>(&format!(
        "SELECT {USER_COLS} FROM limebot_users WHERE id = ? LIMIT 1"
    ))
    .bind(uid)
    .fetch_optional(pool)
    .await?;
    Ok(r.map(Into::into))
}

pub async fn referral_user_by_tg_id(tg_id: i64) -> Result<Option<ReferralUser>> {
    let pool = pool().await?;
    let r = sqlx::query_as::<_, ReferralUserRow>(&format!(
        "SELECT {USER_COLS} FROM limebot_users WHERE telegram_id = ? LIMIT 1"
    ))
    .bind(tg_id)
    .fetch_optional(pool)
    .await?;
    Ok(r.map(Into::into))
}

pub async fn referral_user_by_code(code: &str) -> Result<Option<ReferralUser>> {
    let pool = pool().await?;
    let r = sqlx::query_as::<_, ReferralUserRow>(&format!(
        "SELECT {USER_COLS} FROM limebot_users WHERE referral_code = ? LIMIT 1"
    ))
    .bind(code)
    .fetch_optional(pool)
    .await?;
    Ok(r.map(Into::into))
}

pub async fn bind_referral(user_id: u64, inviter_id: u64) -> Result<()> {
    let pool = pool().await?;
    sqlx::query("UPDATE limebot_users SET referred_by = ?, referral_bound_at = NOW() WHERE id = ? AND referred_by IS NULL")
        .bind(inviter_id).bind(user_id).execute(pool).await?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct AuthUser {
    pub id: u64,
    pub display_name: String,
    pub email: Option<String>,
    pub telegram_username: Option<String>,
    pub photo_url: Option<String>,
    pub referral_code: String,
    pub is_admin: bool,
    pub status: String,
    pub created_at: Option<String>,
    pub last_login_at: Option<String>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct EmailVerificationRow {
    pub id: u64,
    pub invite_code: Option<String>,
}

#[derive(Debug, Clone)]
pub struct EmailVerificationConsume {
    pub invite_code: Option<String>,
}

/// 通过用户 ID 读取完整用户资料，供登录返回和个人主页使用。
pub async fn auth_user_by_id(user_id: u64) -> Result<Option<AuthUser>> {
    let pool = pool().await?;
    sqlx::query_as::<_, AuthUser>(
        "SELECT CAST(id AS UNSIGNED) AS id, display_name, email, telegram_username, photo_url, referral_code, \
         is_admin, COALESCE(status, 'active') AS status, DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s') AS created_at, \
         DATE_FORMAT(last_login_at, '%Y-%m-%d %H:%i:%s') AS last_login_at \
         FROM limebot_users WHERE id = ? LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await
    .map_err(Into::into)
}

/// 通过 Telegram ID 查用户。
pub async fn auth_user_by_tg_id(telegram_id: i64) -> Result<Option<AuthUser>> {
    let pool = pool().await?;
    sqlx::query_as::<_, AuthUser>(
        "SELECT CAST(id AS UNSIGNED) AS id, display_name, email, telegram_username, photo_url, referral_code, \
         is_admin, COALESCE(status, 'active') AS status, DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s') AS created_at, \
         DATE_FORMAT(last_login_at, '%Y-%m-%d %H:%i:%s') AS last_login_at \
         FROM limebot_users WHERE telegram_id = ? LIMIT 1",
    )
    .bind(telegram_id)
    .fetch_optional(pool)
    .await
    .map_err(Into::into)
}

/// 通过认证账户查用户，provider 例如 email / telegram。
pub async fn auth_user_by_provider(
    provider: &str,
    provider_user_id: &str,
) -> Result<Option<AuthUser>> {
    let pool = pool().await?;
    sqlx::query_as::<_, AuthUser>(
        "SELECT CAST(u.id AS UNSIGNED) AS id, u.display_name, u.email, u.telegram_username, u.photo_url, \
         u.referral_code, u.is_admin, COALESCE(u.status, 'active') AS status, DATE_FORMAT(u.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, \
         DATE_FORMAT(u.last_login_at, '%Y-%m-%d %H:%i:%s') AS last_login_at \
         FROM limebot_user_auth_accounts a \
         JOIN limebot_users u ON u.id = a.user_id \
         WHERE a.provider = ? AND a.provider_user_id = ? LIMIT 1",
    )
    .bind(provider)
    .bind(provider_user_id)
    .fetch_optional(pool)
    .await
    .map_err(Into::into)
}

/// 记录用户最近登录时间。
pub async fn touch_last_login(user_id: u64) -> Result<()> {
    let pool = pool().await?;
    sqlx::query("UPDATE limebot_users SET last_login_at = NOW() WHERE id = ?")
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct AdminUserRecord {
    pub id: u64,
    pub display_name: String,
    pub email: Option<String>,
    pub telegram_username: Option<String>,
    pub wallet_address: Option<String>,
    pub owner_address: Option<String>,
    pub deposit_wallet_address: Option<String>,
    pub referral_code: String,
    pub referred_by: Option<u64>,
    pub is_admin: bool,
    pub status: String,
    pub trade_count: u64,
    pub task_count: u64,
    pub wallet_count: u64,
    pub trade_value_usdc: Option<String>,
    pub created_at: Option<String>,
    pub last_login_at: Option<String>,
}

fn admin_user_select() -> &'static str {
    "SELECT CAST(u.id AS UNSIGNED) AS id, u.display_name, u.email, u.telegram_username, \
     u.wallet_address, u.owner_address, u.deposit_wallet_address, u.referral_code, \
     CAST(u.referred_by AS UNSIGNED) AS referred_by, u.is_admin, COALESCE(u.status, 'active') AS status, \
     CAST((SELECT COUNT(*) FROM limebot_follow_trades t WHERE t.user_id = u.id) AS UNSIGNED) AS trade_count, \
     CAST((SELECT COUNT(*) FROM limebot_follow_tasks ft WHERE ft.user_id = u.id AND ft.is_deleted = 0) AS UNSIGNED) AS task_count, \
     CAST((SELECT COUNT(*) FROM limebot_wallet_private_keys w WHERE w.user_id = u.id AND w.is_deleted = 0) AS UNSIGNED) AS wallet_count, \
     CAST((SELECT COALESCE(SUM(CAST(NULLIF(t2.trade_value_usdc, '') AS DECIMAL(20,6))), 0) FROM limebot_follow_trades t2 WHERE t2.user_id = u.id) AS CHAR) AS trade_value_usdc, \
     DATE_FORMAT(u.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, \
     DATE_FORMAT(u.last_login_at, '%Y-%m-%d %H:%i:%s') AS last_login_at \
     FROM limebot_users u"
}

pub async fn admin_list_users(
    search: Option<&str>,
    status: Option<&str>,
    limit: u32,
    offset: u32,
) -> Result<Vec<AdminUserRecord>> {
    let pool = pool().await?;
    let mut qb = QueryBuilder::<MySql>::new(admin_user_select());
    let mut has_where = false;

    if let Some(status) = status.map(str::trim).filter(|v| !v.is_empty() && *v != "all") {
        qb.push(" WHERE COALESCE(u.status, 'active') = ");
        qb.push_bind(status);
        has_where = true;
    }

    if let Some(search) = search.map(str::trim).filter(|v| !v.is_empty()) {
        qb.push(if has_where { " AND " } else { " WHERE " });
        let like = format!("%{search}%");
        qb.push("(u.display_name LIKE ");
        qb.push_bind(like.clone());
        qb.push(" OR u.email LIKE ");
        qb.push_bind(like.clone());
        qb.push(" OR u.telegram_username LIKE ");
        qb.push_bind(like.clone());
        qb.push(" OR u.wallet_address LIKE ");
        qb.push_bind(like.clone());
        qb.push(" OR u.referral_code LIKE ");
        qb.push_bind(like);
        qb.push(")");
    }

    qb.push(" ORDER BY u.id DESC LIMIT ");
    qb.push_bind(limit.min(500).max(1));
    qb.push(" OFFSET ");
    qb.push_bind(offset);

    qb.build_query_as::<AdminUserRecord>()
        .fetch_all(pool)
        .await
        .map_err(Into::into)
}

pub async fn admin_user_detail(user_id: u64) -> Result<Option<AdminUserRecord>> {
    let pool = pool().await?;
    sqlx::query_as::<_, AdminUserRecord>(&format!("{} WHERE u.id = ? LIMIT 1", admin_user_select()))
        .bind(user_id)
        .fetch_optional(pool)
        .await
        .map_err(Into::into)
}

pub async fn admin_set_user_status(user_id: u64, status: &str) -> Result<u64> {
    let pool = pool().await?;
    let result = sqlx::query("UPDATE limebot_users SET status = ? WHERE id = ?")
        .bind(status)
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}

pub async fn stop_user_follow_tasks(user_id: u64) -> Result<()> {
    let pool = pool().await?;
    sqlx::query("UPDATE limebot_follow_tasks SET status = 'stopped', stopped_at = NOW() WHERE user_id = ? AND status = 'running'")
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn admin_list_user_trades(user_id: u64, limit: u32) -> Result<Vec<FollowTradeRecord>> {
    list_follow_trades(user_id, limit.min(500).max(1)).await
}

pub async fn admin_list_user_wallets(user_id: u64) -> Result<Vec<StoredWallet>> {
    list_wallets(user_id).await
}

pub async fn admin_list_user_tasks(user_id: u64) -> Result<Vec<FollowTaskRecord>> {
    list_follow_tasks(user_id).await
}

/// 建立或刷新认证账户绑定，方便未来扩展多种登录方式。
pub async fn upsert_auth_account(
    user_id: u64,
    provider: &str,
    provider_user_id: &str,
    provider_email: Option<&str>,
    verified: bool,
) -> Result<()> {
    let pool = pool().await?;
    sqlx::query(
        "INSERT INTO limebot_user_auth_accounts (user_id, provider, provider_user_id, provider_email, verified_at) \
         VALUES (?, ?, ?, ?, ?) \
         ON DUPLICATE KEY UPDATE user_id = VALUES(user_id), provider_email = VALUES(provider_email), \
         verified_at = VALUES(verified_at)",
    )
    .bind(user_id)
    .bind(provider)
    .bind(provider_user_id)
    .bind(provider_email)
    .bind(if verified {
        Some(chrono::Utc::now().naive_utc())
    } else {
        None
    })
    .execute(pool)
    .await?;
    Ok(())
}

/// 创建邮箱用户，并在 users / auth_accounts 两张表中同步。
pub async fn create_email_user(email: &str, display_name: &str) -> Result<AuthUser> {
    let pool = pool().await?;
    let referral_code = loop {
        let code = crate::referral::generate_public_referral_code();
        let exists: Option<u64> =
            sqlx::query_scalar("SELECT CAST(id AS UNSIGNED) FROM limebot_users WHERE referral_code = ? LIMIT 1")
                .bind(&code)
                .fetch_optional(pool)
                .await?;
        if exists.is_none() {
            break code;
        }
    };

    let result = sqlx::query(
        "INSERT INTO limebot_users (display_name, email, email_verified_at, referral_code, last_login_at) \
         VALUES (?, ?, NOW(), ?, NOW())",
    )
    .bind(display_name)
    .bind(email)
    .bind(&referral_code)
    .execute(pool)
    .await?;

    let user_id = result.last_insert_id();
    upsert_auth_account(user_id, "email", email, Some(email), true).await?;

    auth_user_by_id(user_id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("创建邮箱用户后读取失败"))
}

/// 更新 Telegram 用户的认证账户映射，保持多登录体系一致。
pub async fn ensure_telegram_auth_account(user_id: u64, telegram_id: i64) -> Result<()> {
    upsert_auth_account(user_id, "telegram", &telegram_id.to_string(), None, true).await
}

fn seeded_public_avatar(seed: &str) -> String {
    let hash = seed
        .bytes()
        .fold(0_u32, |acc, byte| acc.wrapping_mul(31).wrapping_add(byte as u32));
    format!("/p{}.png", hash % 15 + 1)
}

/// 创建钱包登录用户，并在认证账户表中同步记录 provider 绑定。
pub async fn create_wallet_user(
    provider: &str,
    provider_user_id: &str,
    display_name: &str,
    wallet_address: &str,
) -> Result<AuthUser> {
    let pool = pool().await?;
    let photo_url = seeded_public_avatar(wallet_address);
    let referral_code = loop {
        let code = crate::referral::generate_public_referral_code();
        let exists: Option<u64> =
            sqlx::query_scalar("SELECT CAST(id AS UNSIGNED) FROM limebot_users WHERE referral_code = ? LIMIT 1")
                .bind(&code)
                .fetch_optional(pool)
                .await?;
        if exists.is_none() {
            break code;
        }
    };

    let result = sqlx::query(
        "INSERT INTO limebot_users (display_name, wallet_address, photo_url, referral_code, last_login_at) \
         VALUES (?, ?, ?, ?, NOW())",
    )
    .bind(display_name)
    .bind(wallet_address)
    .bind(&photo_url)
    .bind(&referral_code)
    .execute(pool)
    .await?;

    let user_id = result.last_insert_id();
    upsert_auth_account(user_id, provider, provider_user_id, None, true).await?;

    auth_user_by_id(user_id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("创建钱包用户后读取失败"))
}

/// 当用户通过钱包登录时，刷新 users 表里的主钱包地址展示字段。
pub async fn update_user_wallet_address(
    user_id: u64,
    wallet_address: &str,
    default_photo_url: Option<&str>,
) -> Result<()> {
    let pool = pool().await?;
    sqlx::query("UPDATE limebot_users SET wallet_address = ?, photo_url = COALESCE(photo_url, ?), last_login_at = NOW() WHERE id = ?")
        .bind(wallet_address)
        .bind(default_photo_url)
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// 保存邮箱验证码（只保留最近一条未消费记录即可）。
pub async fn save_email_verification_code(
    email: &str,
    purpose: &str,
    code_hash: &str,
    invite_code: Option<&str>,
) -> Result<()> {
    let pool = pool().await?;
    sqlx::query(
        "UPDATE limebot_email_verification_codes SET consumed_at = NOW() \
         WHERE email = ? AND purpose = ? AND consumed_at IS NULL",
    )
    .bind(email)
    .bind(purpose)
    .execute(pool)
    .await?;

    sqlx::query(
        "INSERT INTO limebot_email_verification_codes (email, purpose, code_hash, invite_code, expires_at) \
         VALUES (?, ?, ?, ?, DATE_ADD(NOW(), INTERVAL 10 MINUTE))",
    )
    .bind(email)
    .bind(purpose)
    .bind(code_hash)
    .bind(invite_code)
    .execute(pool)
    .await?;
    Ok(())
}

/// 保存钱包签名登录 nonce；每次请求会使同 provider + address 的旧 nonce 失效。
pub async fn save_wallet_login_nonce(
    provider: &str,
    address: &str,
    nonce: &str,
    mode: &str,
    invite_code: Option<&str>,
) -> Result<()> {
    let pool = pool().await?;
    sqlx::query(
        "UPDATE limebot_wallet_login_nonces SET consumed_at = NOW() \
         WHERE provider = ? AND address = ? AND consumed_at IS NULL",
    )
    .bind(provider)
    .bind(address)
    .execute(pool)
    .await?;

    sqlx::query(
        "INSERT INTO limebot_wallet_login_nonces (provider, address, nonce, mode, invite_code, expires_at) \
         VALUES (?, ?, ?, ?, ?, DATE_ADD(NOW(), INTERVAL 10 MINUTE))",
    )
    .bind(provider)
    .bind(address)
    .bind(nonce)
    .bind(mode)
    .bind(invite_code)
    .execute(pool)
    .await?;
    Ok(())
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct WalletNonceRow {
    pub id: u64,
    pub invite_code: Option<String>,
}

#[derive(Debug, Clone)]
pub struct WalletNonceConsume {
    pub invite_code: Option<String>,
}

/// 消费一次钱包签名登录 nonce，返回注册阶段绑定的邀请码。
pub async fn consume_wallet_login_nonce(
    provider: &str,
    address: &str,
    nonce: &str,
    mode: &str,
) -> Result<Option<WalletNonceConsume>> {
    let pool = pool().await?;
    let row = sqlx::query_as::<_, WalletNonceRow>(
        "SELECT CAST(id AS UNSIGNED) AS id, invite_code \
         FROM limebot_wallet_login_nonces \
         WHERE provider = ? AND address = ? AND nonce = ? AND mode = ? \
           AND consumed_at IS NULL AND expires_at > NOW() \
         ORDER BY id DESC LIMIT 1",
    )
    .bind(provider)
    .bind(address)
    .bind(nonce)
    .bind(mode)
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        return Ok(None);
    };

    sqlx::query("UPDATE limebot_wallet_login_nonces SET consumed_at = NOW() WHERE id = ?")
        .bind(row.id)
        .execute(pool)
        .await?;

    Ok(Some(WalletNonceConsume {
        invite_code: row.invite_code,
    }))
}

/// 消费邮箱验证码，返回注册时携带的邀请码。
pub async fn consume_email_verification_code(
    email: &str,
    purpose: &str,
    code_hash: &str,
) -> Result<Option<EmailVerificationConsume>> {
    let pool = pool().await?;
    let row = sqlx::query_as::<_, EmailVerificationRow>(
        "SELECT CAST(id AS UNSIGNED) AS id, invite_code \
         FROM limebot_email_verification_codes \
         WHERE email = ? AND purpose = ? AND code_hash = ? AND consumed_at IS NULL AND expires_at > NOW() \
         ORDER BY id DESC LIMIT 1",
    )
    .bind(email)
    .bind(purpose)
    .bind(code_hash)
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        return Ok(None);
    };

    sqlx::query("UPDATE limebot_email_verification_codes SET consumed_at = NOW() WHERE id = ?")
        .bind(row.id)
        .execute(pool)
        .await?;
    Ok(Some(EmailVerificationConsume {
        invite_code: row.invite_code,
    }))
}

// ── Commission stats ──

pub struct CommissionStats {
    pub available: f64,
    pub total: f64,
    pub withdrawn: f64,
}

pub async fn referral_commission_stats(user_id: u64) -> Result<CommissionStats> {
    let pool = pool().await?;
    let total: f64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(commission_usdc), 0) FROM limebot_referral_commissions WHERE inviter_user_id = ?")
        .bind(user_id).fetch_one(pool).await.unwrap_or(0.0);
    let available: f64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(commission_usdc), 0) FROM limebot_referral_commissions WHERE inviter_user_id = ? AND status = 'available'")
        .bind(user_id).fetch_one(pool).await.unwrap_or(0.0);
    let withdrawn: f64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(commission_usdc), 0) FROM limebot_referral_commissions WHERE inviter_user_id = ? AND status = 'withdrawn'")
        .bind(user_id).fetch_one(pool).await.unwrap_or(0.0);
    Ok(CommissionStats {
        available,
        total,
        withdrawn,
    })
}

pub struct InviteeCounts {
    pub total: u64,
    pub level1: u64,
    pub level2: u64,
    pub level3: u64,
}

pub async fn referral_invitee_counts(user_id: u64) -> Result<InviteeCounts> {
    let pool = pool().await?;
    let l1: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM limebot_users WHERE referred_by = ?")
        .bind(user_id)
        .fetch_one(pool)
        .await
        .unwrap_or(0);
    // Level 2: users referred by my level-1 invitees
    let l2: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM limebot_users u2 WHERE u2.referred_by IN (SELECT id FROM limebot_users WHERE referred_by = ?)")
        .bind(user_id).fetch_one(pool).await.unwrap_or(0);
    // Level 3
    let l3: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM limebot_users u3 WHERE u3.referred_by IN (SELECT u2.id FROM limebot_users u2 WHERE u2.referred_by IN (SELECT id FROM limebot_users WHERE referred_by = ?))")
        .bind(user_id).fetch_one(pool).await.unwrap_or(0);
    Ok(InviteeCounts {
        total: (l1 + l2 + l3) as u64,
        level1: l1 as u64,
        level2: l2 as u64,
        level3: l3 as u64,
    })
}

pub async fn referral_pending_withdrawal_sum(user_id: u64) -> Result<f64> {
    let pool = pool().await?;
    let v: f64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount_usdc), 0) FROM limebot_referral_withdrawals WHERE user_id = ? AND status IN ('pending', 'approved')")
        .bind(user_id).fetch_one(pool).await.unwrap_or(0.0);
    Ok(v)
}

// ── Invitees list ──

#[derive(Debug, sqlx::FromRow)]
struct ReferralInviteeRow {
    id: u64,
    display_name: String,
    wallet_address: Option<String>,
    joined_at: Option<String>,
    level: u64,
}

pub async fn referral_invitees(user_id: u64) -> Result<Vec<Value>> {
    let pool = pool().await?;
    let rows = sqlx::query_as::<_, ReferralInviteeRow>(
        r#"
        SELECT *
        FROM (
            SELECT
                CAST(id AS UNSIGNED) AS id,
                display_name,
                wallet_address,
                DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s') AS joined_at,
                CAST(1 AS UNSIGNED) AS level
            FROM limebot_users
            WHERE referred_by = ?
            UNION ALL
            SELECT
                CAST(u2.id AS UNSIGNED) AS id,
                u2.display_name,
                u2.wallet_address,
                DATE_FORMAT(u2.created_at, '%Y-%m-%d %H:%i:%s') AS joined_at,
                CAST(2 AS UNSIGNED) AS level
            FROM limebot_users u2
            WHERE u2.referred_by IN (SELECT id FROM limebot_users WHERE referred_by = ?)
            UNION ALL
            SELECT
                CAST(u3.id AS UNSIGNED) AS id,
                u3.display_name,
                u3.wallet_address,
                DATE_FORMAT(u3.created_at, '%Y-%m-%d %H:%i:%s') AS joined_at,
                CAST(3 AS UNSIGNED) AS level
            FROM limebot_users u3
            WHERE u3.referred_by IN (
                SELECT u2.id FROM limebot_users u2
                WHERE u2.referred_by IN (SELECT id FROM limebot_users WHERE referred_by = ?)
            )
        ) invitees
        ORDER BY level ASC, id DESC
        "#,
    )
    .bind(user_id)
    .bind(user_id)
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let mut items = Vec::new();
    for row in &rows {
        let tv: f64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(trade_value_usdc), 0) FROM limebot_referral_commissions WHERE referred_user_id = ? AND inviter_user_id = ?")
            .bind(row.id).bind(user_id).fetch_one(pool).await.unwrap_or(0.0);
        let tc: f64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(commission_usdc), 0) FROM limebot_referral_commissions WHERE referred_user_id = ? AND inviter_user_id = ?")
            .bind(row.id).bind(user_id).fetch_one(pool).await.unwrap_or(0.0);
        items.push(serde_json::json!({
            "userId": row.id, "username": row.display_name, "wallet": row.wallet_address.clone().unwrap_or_default(),
            "level": row.level, "joinedAt": row.joined_at, "totalTradeValue": format!("{tv:.6}"),
            "totalCommissionGenerated": format!("{tc:.6}")
        }));
    }
    Ok(items)
}

// ── Commission list ──

pub async fn referral_commissions_list(
    user_id: u64,
    level: Option<u32>,
    status: Option<&str>,
    limit: u64,
    offset: u64,
) -> Result<(Vec<Value>, u64)> {
    let pool = pool().await?;
    let mut where_parts = vec!["c.inviter_user_id = ?".to_owned()];
    if let Some(l) = level {
        where_parts.push(format!("c.level = {l}"));
    }
    if let Some(s) = status {
        where_parts.push(format!("c.status = '{s}'"));
    }
    let where_clause = where_parts.join(" AND ");

    let count_sql =
        format!("SELECT COUNT(*) FROM limebot_referral_commissions c WHERE {where_clause}");
    let total: i64 = sqlx::query_scalar(&count_sql)
        .bind(user_id)
        .fetch_one(pool)
        .await
        .unwrap_or(0);

    let data_sql = format!(
        "SELECT c.id, c.level, u.display_name AS referred_name, c.source_trade_id, \
         c.trade_value_usdc, c.platform_fee_usdc, c.commission_rate, c.commission_usdc, \
         c.status, DATE_FORMAT(c.created_at, '%Y-%m-%d %H:%i:%s') AS created_at \
         FROM limebot_referral_commissions c \
         LEFT JOIN limebot_users u ON u.id = c.referred_user_id \
         WHERE {where_clause} ORDER BY c.id DESC LIMIT ? OFFSET ?"
    );

    let rows = sqlx::query_as::<
        _,
        (
            u64,
            u32,
            Option<String>,
            u64,
            f64,
            f64,
            f64,
            f64,
            String,
            Option<String>,
        ),
    >(&data_sql)
    .bind(user_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await
    .unwrap_or_default();

    let items: Vec<Value> = rows
        .into_iter()
        .map(|(id, level, name, tid, tv, pf, cr, cu, st, ca)| {
            serde_json::json!({
                "id": id, "level": level, "referredUser": name.unwrap_or_default(),
                "sourceTradeId": tid, "tradeValueUsdc": format!("{tv:.6}"),
                "platformFeeUsdc": format!("{pf:.6}"), "commissionRate": format!("{cr:.6}"),
                "commissionUsdc": format!("{cu:.6}"), "status": st,
                "createdAt": ca.unwrap_or_default()
            })
        })
        .collect();

    Ok((items, total as u64))
}

// ── Withdrawal CRUD ──

pub async fn referral_withdrawals_list(user_id: u64) -> Result<Vec<Value>> {
    let pool = pool().await?;
    let rows = sqlx::query_as::<_, (u64, f64, String, String, String, Option<String>, Option<String>, Option<String>, Option<String>)>(
        "SELECT id, amount_usdc, payout_address, chain, status, tx_hash, reject_reason, \
         DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s'), DATE_FORMAT(completed_at, '%Y-%m-%d %H:%i:%s') \
         FROM limebot_referral_withdrawals WHERE user_id = ? ORDER BY id DESC")
        .bind(user_id).fetch_all(pool).await.unwrap_or_default();

    Ok(rows
        .into_iter()
        .map(|(id, amt, addr, chain, st, tx, rr, ca, comp)| {
            serde_json::json!({
                "id": id, "amountUsdc": format!("{amt:.6}"), "payoutAddress": addr,
                "chain": chain, "status": st, "txHash": tx, "rejectReason": rr,
                "createdAt": ca, "completedAt": comp
            })
        })
        .collect())
}

pub async fn create_referral_withdrawal(
    user_id: u64,
    amount: f64,
    address: &str,
    chain: &str,
) -> Result<()> {
    let pool = pool().await?;
    let res = sqlx::query(
        "INSERT INTO limebot_referral_withdrawals (user_id, amount_usdc, payout_address, chain) VALUES (?, ?, ?, ?)")
        .bind(user_id).bind(amount).bind(address).bind(chain)
        .execute(pool).await?;
    let wid = res.last_insert_id();

    // Freeze enough commissions
    sqlx::query(
        "UPDATE limebot_referral_commissions SET status = 'frozen', withdrawal_id = ? \
         WHERE inviter_user_id = ? AND status = 'available' ORDER BY id ASC LIMIT 999999",
    )
    .bind(wid)
    .bind(user_id)
    .execute(pool)
    .await?;
    // Note: simplified — freezes all available. A production system would track exact amounts.
    Ok(())
}

pub async fn referral_all_withdrawals() -> Result<Vec<Value>> {
    let pool = pool().await?;
    let rows = sqlx::query_as::<_, (u64, u64, f64, String, String, String, Option<String>, Option<String>, Option<String>, Option<String>)>(
        "SELECT w.id, w.user_id, w.amount_usdc, w.payout_address, w.chain, w.status, w.tx_hash, w.reject_reason, \
         DATE_FORMAT(w.created_at, '%Y-%m-%d %H:%i:%s'), DATE_FORMAT(w.completed_at, '%Y-%m-%d %H:%i:%s') \
         FROM limebot_referral_withdrawals w ORDER BY w.id DESC")
        .fetch_all(pool).await.unwrap_or_default();

    Ok(rows
        .into_iter()
        .map(|(id, uid, amt, addr, chain, st, tx, rr, ca, comp)| {
            serde_json::json!({
                "id": id, "userId": uid, "amountUsdc": format!("{amt:.6}"),
                "payoutAddress": addr, "chain": chain, "status": st, "txHash": tx,
                "rejectReason": rr, "createdAt": ca, "completedAt": comp
            })
        })
        .collect())
}

pub async fn referral_update_withdrawal_status(
    wid: u64,
    status: &str,
    tx_hash: Option<&str>,
    reason: Option<&str>,
) -> Result<()> {
    let pool = pool().await?;
    let completed = if status == "completed" {
        "NOW()"
    } else {
        "completed_at"
    };
    let sql = format!(
        "UPDATE limebot_referral_withdrawals SET status = ?, tx_hash = COALESCE(?, tx_hash), \
         reject_reason = COALESCE(?, reject_reason), completed_at = {completed} WHERE id = ?"
    );
    sqlx::query(&sql)
        .bind(status)
        .bind(tx_hash)
        .bind(reason)
        .bind(wid)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn referral_mark_commissions_withdrawn(withdrawal_id: u64) -> Result<()> {
    let pool = pool().await?;
    sqlx::query("UPDATE limebot_referral_commissions SET status = 'withdrawn' WHERE withdrawal_id = ? AND status = 'frozen'")
        .bind(withdrawal_id).execute(pool).await?;
    Ok(())
}

pub async fn referral_unfreeze_commissions(withdrawal_id: u64) -> Result<()> {
    let pool = pool().await?;
    sqlx::query("UPDATE limebot_referral_commissions SET status = 'available', withdrawal_id = NULL WHERE withdrawal_id = ? AND status = 'frozen'")
        .bind(withdrawal_id).execute(pool).await?;
    Ok(())
}

// ── Commission insert (idempotent) ──

pub async fn insert_referral_commission(
    inviter_id: u64,
    referred_id: u64,
    trade_id: u64,
    level: u32,
    trade_value: f64,
    platform_fee: f64,
    rate: f64,
    commission: f64,
) -> Result<()> {
    let pool = pool().await?;
    sqlx::query(
        "INSERT IGNORE INTO limebot_referral_commissions \
         (inviter_user_id, referred_user_id, source_trade_id, level, trade_value_usdc, platform_fee_usdc, commission_rate, commission_usdc) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
        .bind(inviter_id).bind(referred_id).bind(trade_id).bind(level)
        .bind(trade_value).bind(platform_fee).bind(rate).bind(commission)
        .execute(pool).await?;
    Ok(())
}

pub async fn insert_platform_fee(
    user_id: u64,
    trade_id: u64,
    trade_value: f64,
    fee_rate: f64,
    fee_usdc: f64,
) -> Result<()> {
    let pool = pool().await?;
    sqlx::query(
        "INSERT IGNORE INTO limebot_platform_fees \
         (user_id, source_trade_id, trade_value_usdc, fee_rate, fee_usdc) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(user_id)
    .bind(trade_id)
    .bind(trade_value)
    .bind(fee_rate)
    .bind(fee_usdc)
    .execute(pool)
    .await?;
    Ok(())
}

// ── Follow trade by ID (for commission engine) ──

pub async fn follow_trade_by_id(id: u64) -> Result<Option<FollowTradeRecord>> {
    let pool = pool().await?;
    let r = sqlx::query_as::<_, FollowTradeRecord>(
        "SELECT id, user_id, target_user, source, tx_hash, dedupe_key, token_id, side, \
         leader_price, follow_price, leader_size, follow_size, trade_value_usdc, \
         fee_usdc, order_id, order_status, wallet_id, status, reason, error_msg, local_time, \
         DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s') AS created_at \
         FROM limebot_follow_trades WHERE id = ? LIMIT 1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(r)
}
pub async fn get_wallet(user_id: u64, wallet_id: &str) -> Result<Option<StoredWallet>> {
    let pool = pool().await?;
    let r = sqlx::query_as::<_, WalletRow>(
        "SELECT wallet_id, name, owner_address, polymarket_wallet, private_key, \
         CAST(signature_type AS UNSIGNED) AS signature_type, wallet_type, source, deploy_state, \
         relayer_transaction_id, created_at_local \
         FROM limebot_wallet_private_keys WHERE user_id = ? AND wallet_id = ? LIMIT 1",
    )
    .bind(user_id)
    .bind(wallet_id)
    .fetch_optional(pool)
    .await?;
    Ok(r.map(Into::into))
}

pub async fn update_wallet_name(user_id: u64, wallet_id: &str, name: &str) -> Result<()> {
    let pool = pool().await?;
    sqlx::query(
        "UPDATE limebot_wallet_private_keys SET name = ? WHERE user_id = ? AND wallet_id = ?",
    )
    .bind(name)
    .bind(user_id)
    .bind(wallet_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// 查询当前用户保存过的普通/PRO 配置，只返回未软删除的数据。
pub async fn list_named_configs(user_id: u64) -> Result<Vec<NamedConfig>> {
    let pool = pool().await?;
    let r = sqlx::query_as::<_, NamedConfig>(
        "SELECT CAST(id AS UNSIGNED) AS id, CAST(user_id AS UNSIGNED) AS user_id, name, config_type, \
         COALESCE(scope, 'profile') AS scope, target_user, config_json, \
         DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s') as created_at, \
         DATE_FORMAT(updated_at, '%Y-%m-%d %H:%i:%s') as updated_at \
         FROM limebot_named_configs \
         WHERE user_id = ? AND is_deleted = 0 \
         ORDER BY FIELD(COALESCE(scope, 'profile'), 'system', 'user_default', 'address', 'profile'), updated_at DESC, id DESC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    Ok(r)
}

/// 按 scope 查询一条配置，用于计算“系统参数 -> 默认配置 -> 地址配置”的最终配置。
pub async fn load_scoped_named_config(
    user_id: u64,
    scope: &str,
    target_user: Option<&str>,
    config_type: Option<&str>,
) -> Result<Option<NamedConfig>> {
    let pool = pool().await?;
    let r = sqlx::query_as::<_, NamedConfig>(
        "SELECT CAST(id AS UNSIGNED) AS id, CAST(user_id AS UNSIGNED) AS user_id, name, config_type, \
         COALESCE(scope, 'profile') AS scope, target_user, config_json, \
         DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s') as created_at, \
         DATE_FORMAT(updated_at, '%Y-%m-%d %H:%i:%s') as updated_at \
         FROM limebot_named_configs \
         WHERE user_id = ? \
           AND COALESCE(scope, 'profile') = ? \
           AND ((? IS NULL AND target_user IS NULL) OR LOWER(target_user) = LOWER(?)) \
           AND (? IS NULL OR config_type = ?) \
           AND is_deleted = 0 \
         ORDER BY updated_at DESC, id DESC \
         LIMIT 1",
    )
    .bind(user_id)
    .bind(scope)
    .bind(target_user)
    .bind(target_user)
    .bind(config_type)
    .bind(config_type)
    .fetch_optional(pool)
    .await?;
    Ok(r)
}

/// 新增或更新配置项；scope 用于区分系统参数、用户默认配置、地址专属配置和普通模板。
pub async fn save_named_config(
    user_id: u64,
    id: Option<u64>,
    name: &str,
    config_type: &str,
    config_json: &Value,
    scope: &str,
    target_user: Option<&str>,
) -> Result<u64> {
    let pool = pool().await?;
    let json_str = config_json.to_string();
    let normalized_scope = if scope.trim().is_empty() {
        "profile"
    } else {
        scope.trim()
    };
    let target_user = target_user.map(str::trim).filter(|v| !v.is_empty());
    let existing_id = if let Some(id) = id {
        Some(id)
    } else if normalized_scope == "profile" {
        None
    } else {
        sqlx::query_scalar::<_, u64>(
            "SELECT CAST(id AS UNSIGNED) FROM limebot_named_configs \
             WHERE user_id = ? \
               AND COALESCE(scope, 'profile') = ? \
               AND config_type = ? \
               AND ((? IS NULL AND target_user IS NULL) OR LOWER(target_user) = LOWER(?)) \
               AND is_deleted = 0 \
             ORDER BY updated_at DESC, id DESC \
             LIMIT 1",
        )
        .bind(user_id)
        .bind(normalized_scope)
        .bind(config_type)
        .bind(target_user)
        .bind(target_user)
        .fetch_optional(pool)
        .await?
    };

    if let Some(id) = existing_id {
        sqlx::query("UPDATE limebot_named_configs SET name = ?, config_type = ?, scope = ?, target_user = ?, config_json = ?, is_deleted = 0, deleted_at = NULL WHERE id = ? AND user_id = ?")
            .bind(name).bind(config_type).bind(normalized_scope).bind(target_user).bind(json_str).bind(id).bind(user_id)
            .execute(pool).await?;
        Ok(id)
    } else {
        let r = sqlx::query("INSERT INTO limebot_named_configs (user_id, name, config_type, scope, target_user, config_json) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(user_id).bind(name).bind(config_type).bind(normalized_scope).bind(target_user).bind(json_str)
            .execute(pool).await?;
        Ok(r.last_insert_id())
    }
}

/// 软删除配置项，避免数据库用户需要 DELETE 权限，也方便后续审计恢复。
pub async fn delete_named_config(user_id: u64, id: u64) -> Result<()> {
    let pool = pool().await?;
    sqlx::query("UPDATE limebot_named_configs SET is_deleted = 1, deleted_at = NOW() WHERE id = ? AND user_id = ?")
        .bind(id).bind(user_id)
        .execute(pool).await?;
    Ok(())
}

/// 读取用户收藏地址列表。
pub async fn list_saved_addresses(user_id: u64) -> Result<Vec<crate::types::SavedAddress>> {
    let pool = pool().await?;
    sqlx::query_as::<_, crate::types::SavedAddress>(
        "SELECT CAST(id AS UNSIGNED) AS id, CAST(user_id AS UNSIGNED) AS user_id, address, label, notes, source, \
         DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s') AS created_at, \
         DATE_FORMAT(updated_at, '%Y-%m-%d %H:%i:%s') AS updated_at \
         FROM limebot_saved_addresses \
         WHERE user_id = ? AND is_deleted = 0 \
         ORDER BY updated_at DESC, id DESC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
    .map_err(Into::into)
}

/// 保存或更新一条收藏地址。
pub async fn save_saved_address(
    user_id: u64,
    address: &str,
    label: &str,
    notes: Option<&str>,
    source: Option<&str>,
) -> Result<u64> {
    let pool = pool().await?;
    let existing_id = sqlx::query_scalar::<_, u64>(
        "SELECT CAST(id AS UNSIGNED) FROM limebot_saved_addresses WHERE user_id = ? AND LOWER(address) = LOWER(?) LIMIT 1",
    )
    .bind(user_id)
    .bind(address)
    .fetch_optional(pool)
    .await?;

    if let Some(id) = existing_id {
        sqlx::query(
            "UPDATE limebot_saved_addresses \
             SET label = ?, notes = ?, source = ?, is_deleted = 0, deleted_at = NULL \
             WHERE id = ? AND user_id = ?",
        )
        .bind(label)
        .bind(notes)
        .bind(source)
        .bind(id)
        .bind(user_id)
        .execute(pool)
        .await?;
        Ok(id)
    } else {
        let result = sqlx::query(
            "INSERT INTO limebot_saved_addresses (user_id, address, label, notes, source) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(user_id)
        .bind(address)
        .bind(label)
        .bind(notes)
        .bind(source)
        .execute(pool)
        .await?;
        Ok(result.last_insert_id())
    }
}

/// 软删除收藏地址。
pub async fn delete_saved_address(user_id: u64, id: u64) -> Result<bool> {
    let pool = pool().await?;
    let result = sqlx::query(
        "UPDATE limebot_saved_addresses SET is_deleted = 1, deleted_at = NOW() WHERE id = ? AND user_id = ? AND is_deleted = 0",
    )
    .bind(id)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}
