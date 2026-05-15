//! 钱包管理与 CLOB 认证模块
//!
//! 包含钱包余额查询、CLOB 客户端认证准备、签名类型加载、
//! Polymarket Relayer 交互等钱包生命周期相关逻辑。

use std::collections::HashSet;
use std::env;
use std::str::FromStr as _;

use alloy_primitives::{hex, keccak256};
use anyhow::{Context, Result, anyhow, bail};
use polymarket_client_sdk_v2::auth::*;
use polymarket_client_sdk_v2::clob::types::request::BalanceAllowanceRequest;
use polymarket_client_sdk_v2::clob::types::{AssetType, SignatureType};
use polymarket_client_sdk_v2::clob::{Client as ClobClient, Config as ClobConfig};
use polymarket_client_sdk_v2::types::{Address, B256, Decimal};
use polymarket_client_sdk_v2::{POLYGON, derive_proxy_wallet, derive_safe_wallet};
use serde_json::json;

use crate::types::*;
use crate::util::*;
use crate::{
    CLOB_HOST, DEFAULT_POLYGON_RPC_URL, DEFAULT_PUSD, DEFAULT_USDC, DEPOSIT_WALLET_FACTORY,
};

const DEPOSIT_WALLET_IMPLEMENTATION: &str = "0x58CA52ebe0DadfdF531Cde7062e76746de4Db1eB";
const ERC1967_CONST1: &str = "cc3735a920a3ca505d382bbc545af43d6000803e6038573d6000fd5b3d6000f3";
const ERC1967_CONST2: &str = "5155f3363d3d373d3d363d7f360894a13ba1a3210667c828492db98dca3e2076";
const ERC1967_PREFIX: u128 = 0x61003d3d8160233d3973;

#[derive(Debug, Clone)]
pub struct InferredPolymarketWallet {
    pub address: Option<String>,
    pub signature_type: u8,
    pub deploy_state: String,
}

fn signature_type_from_u8(raw: u8) -> Result<SignatureType> {
    match raw {
        0 => Ok(SignatureType::Eoa),
        1 => Ok(SignatureType::Proxy),
        2 => Ok(SignatureType::GnosisSafe),
        3 => Ok(SignatureType::Poly1271),
        other => bail!("signature_type 只支持 0/1/2/3，当前是: {other}"),
    }
}

/// 从环境变量读取 Builder Code；配置后 SDK 会把它自动附加到每笔订单上，用于收取 Builder Fee。
fn clob_config_with_builder_code() -> Result<ClobConfig> {
    if let Some(raw) = env::var("POLYMARKET_BUILDER_CODE")
        .ok()
        .or_else(|| env::var("POLY_BUILDER_CODE").ok())
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
    {
        return Ok(ClobConfig::builder()
            .use_server_time(false)
            .builder_code(B256::from_str(&raw).context("POLYMARKET_BUILDER_CODE 必须是 bytes32")?)
            .build());
    }
    Ok(ClobConfig::builder().use_server_time(false).build())
}

/// 从环境变量准备跟单所需的 CLOB 客户端（使用全局私钥）。
pub async fn prepare_follow(
    config: Config,
) -> Result<PreparedFollow<impl Signer + Clone + Send + Sync + 'static>> {
    let signer = LocalSigner::from_str(
        &env::var("PRIVATE_KEY")
            .or_else(|_| env::var("POLYMARKET_PRIVATE_KEY"))
            .context("缺少 PRIVATE_KEY / POLYMARKET_PRIVATE_KEY")?,
    )?
    .with_chain_id(Some(POLYGON));

    let signature_type = load_signature_type()?;
    let funder = load_funder(signature_type, signer.address())?;
    let credentials = load_optional_credentials()?;

    let client_setup_start = std::time::Instant::now();
    let mut auth_builder = ClobClient::new(CLOB_HOST, clob_config_with_builder_code()?)?
        .authentication_builder(&signer)
        .signature_type(signature_type);
    if let Some(credentials) = credentials {
        auth_builder = auth_builder.credentials(credentials);
    }
    if let Some(funder) = funder {
        auth_builder = auth_builder.funder(funder);
    }
    let client = auth_builder.authenticate().await?;
    let client_setup_latency_ms = client_setup_start.elapsed().as_millis() as u64;

    Ok(PreparedFollow {
        config,
        signer,
        client,
        signature_type,
        funder,
        client_setup_latency_ms,
    })
}

/// 从指定钱包准备跟单所需的 CLOB 客户端。
pub async fn prepare_follow_for_wallet(
    config: Config,
    wallet: &StoredWallet,
) -> Result<PreparedFollow<impl Signer + Clone + Send + Sync + 'static>> {
    let private_key = wallet
        .private_key
        .as_deref()
        .context("这个钱包没有私钥，不能用于真实跟单签名")?;
    let signer = LocalSigner::from_str(private_key)?.with_chain_id(Some(POLYGON));
    let signature_type = wallet
        .signature_type
        .map(signature_type_from_u8)
        .transpose()?
        .unwrap_or_else(|| infer_signature_type_from_wallet(wallet, signer.address()));
    let funder = wallet_funder(signature_type, wallet, signer.address())?;

    let client_setup_start = std::time::Instant::now();
    let mut auth_builder = ClobClient::new(CLOB_HOST, clob_config_with_builder_code()?)?
        .authentication_builder(&signer)
        .signature_type(signature_type);
    if let Some(funder) = funder {
        auth_builder = auth_builder.funder(funder);
    }
    let client = auth_builder.authenticate().await?;
    let client_setup_latency_ms = client_setup_start.elapsed().as_millis() as u64;

    Ok(PreparedFollow {
        config,
        signer,
        client,
        signature_type,
        funder,
        client_setup_latency_ms,
    })
}

fn infer_signature_type_from_wallet(
    wallet: &StoredWallet,
    signer_address: Address,
) -> SignatureType {
    let Some(raw_wallet) = wallet.polymarket_wallet.as_deref() else {
        return SignatureType::Eoa;
    };
    let Ok(wallet_address) = Address::from_str(raw_wallet) else {
        return SignatureType::Poly1271;
    };
    if wallet_address == signer_address {
        SignatureType::Eoa
    } else if derive_proxy_wallet(signer_address, POLYGON) == Some(wallet_address) {
        SignatureType::Proxy
    } else if derive_safe_wallet(signer_address, POLYGON) == Some(wallet_address) {
        SignatureType::GnosisSafe
    } else if derive_deposit_wallet(signer_address)
        .map(|v| v == wallet_address)
        .unwrap_or(false)
    {
        SignatureType::Poly1271
    } else {
        SignatureType::Poly1271
    }
}

pub fn classify_signature_type(owner_address: &str, polymarket_wallet: Option<&str>) -> Result<u8> {
    let owner = Address::from_str(owner_address).context("owner 地址非法")?;
    let Some(raw_wallet) = polymarket_wallet.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(0);
    };
    let wallet_address = Address::from_str(raw_wallet).context("Polymarket 钱包地址非法")?;
    if wallet_address == owner {
        Ok(0)
    } else if derive_proxy_wallet(owner, POLYGON) == Some(wallet_address) {
        Ok(1)
    } else if derive_safe_wallet(owner, POLYGON) == Some(wallet_address) {
        Ok(2)
    } else if derive_deposit_wallet(owner)
        .map(|v| v == wallet_address)
        .unwrap_or(false)
    {
        Ok(3)
    } else {
        Ok(3)
    }
}

fn wallet_funder(
    signature_type: SignatureType,
    wallet: &StoredWallet,
    signer_address: Address,
) -> Result<Option<Address>> {
    let configured = wallet
        .polymarket_wallet
        .as_deref()
        .map(Address::from_str)
        .transpose()
        .context("Polymarket 钱包地址非法")?;
    match signature_type {
        SignatureType::Eoa => Ok(None),
        SignatureType::Proxy => Ok(Some(
            configured
                .or_else(|| derive_proxy_wallet(signer_address, POLYGON))
                .context("无法推导 Proxy 钱包地址")?,
        )),
        SignatureType::GnosisSafe => Ok(Some(
            configured
                .or_else(|| derive_safe_wallet(signer_address, POLYGON))
                .context("无法推导 Safe 钱包地址")?,
        )),
        SignatureType::Poly1271 => Ok(Some(
            configured
                .or_else(|| derive_deposit_wallet(signer_address).ok())
                .context("无法推导 Deposit Wallet 地址")?,
        )),
        _ => bail!("当前 SDK 返回了不支持的 SignatureType: {signature_type:?}"),
    }
}

/// 打印跟单启动日志。
pub fn log_follow_start(
    config: &Config,
    signature_type: SignatureType,
    funder: Option<Address>,
    client_setup_latency_ms: u64,
) {
    println!(
        "{}",
        json!({
            "type":"follow_start","target_user":config.target_user.to_string(),
            "ws_urls":config.ws_sources.iter().map(|s|s.ws_url.as_str()).collect::<Vec<_>>(),
            "ws_sources":config.ws_sources.iter().map(|s|s.label.as_str()).collect::<Vec<_>>(),
            "to_filters":config.to_filters,"ping_secs":config.ping_secs,
            "follow_size":crate::FIXED_FOLLOW_SIZE_SHARES,
            "price_buffer":config.price_buffer.to_string(),
            "slippage_pct":config.slippage_pct.as_ref().map(ToString::to_string),
            "follow_fixed_usd":config.follow_fixed_usd.as_ref().map(ToString::to_string),
            "follow_ratio_pct":config.follow_ratio_pct.as_ref().map(ToString::to_string),
            "max_copy_price":config.max_copy_price.as_ref().map(ToString::to_string),
            "fee_rate_bps":config.fee_rate_bps,"follow_workers":config.follow_workers,
            "signature_type":format!("{signature_type:?}"),
            "funder":funder.map(|v|v.to_string()),
            "client_setup_latency_ms":client_setup_latency_ms,
            "started_at_local":now_local(),
        })
    );
}

/// 从环境变量加载签名类型。
pub fn load_signature_type() -> Result<SignatureType> {
    let raw = env::var("SIGNATURE_TYPE")
        .or_else(|_| env::var("POLY_SIGNATURE_TYPE"))
        .unwrap_or_else(|_| "3".to_owned());
    match raw.trim() {
        "0" => Ok(SignatureType::Eoa),
        "1" => Ok(SignatureType::Proxy),
        "2" => Ok(SignatureType::GnosisSafe),
        "3" => Ok(SignatureType::Poly1271),
        other => bail!("SIGNATURE_TYPE 只支持 0/1/2/3，当前是: {other}"),
    }
}

/// 根据签名类型加载 funder 地址。
pub fn load_funder(
    signature_type: SignatureType,
    signer_address: Address,
) -> Result<Option<Address>> {
    let funder = load_optional_address("POLY_FUNDER")?.or(load_optional_address("FUNDER_ADDRESS")?);
    match (signature_type, funder) {
        (SignatureType::Eoa, _) => Ok(None),
        (SignatureType::Proxy, Some(f))
        | (SignatureType::GnosisSafe, Some(f))
        | (SignatureType::Poly1271, Some(f)) => Ok(Some(f)),
        (SignatureType::Proxy, None) => Ok(Some(
            derive_proxy_wallet(signer_address, POLYGON).unwrap_or(signer_address),
        )),
        (SignatureType::GnosisSafe, None) => Ok(Some(
            derive_safe_wallet(signer_address, POLYGON).unwrap_or(signer_address),
        )),
        (SignatureType::Poly1271, None) => bail!(
            "SIGNATURE_TYPE=3 时必须配置 POLY_FUNDER 或 FUNDER_ADDRESS（deposit wallet 地址）"
        ),
        _ => bail!("当前 SDK 返回了不支持的 SignatureType: {signature_type:?}"),
    }
}

/// 从环境变量读取可选地址。
fn load_optional_address(name: &str) -> Result<Option<Address>> {
    let Some(raw) = env::var(name).ok().filter(|v| !v.trim().is_empty()) else {
        return Ok(None);
    };
    Address::from_str(raw.trim())
        .with_context(|| format!("{name} 不是合法地址"))
        .map(Some)
}

/// 根据 owner EOA 推导 POLY_1271 Deposit Wallet 地址。
pub fn derive_deposit_wallet(owner: Address) -> Result<Address> {
    let factory =
        Address::from_str(DEPOSIT_WALLET_FACTORY).context("Deposit Wallet Factory 地址配置错误")?;
    let implementation = Address::from_str(DEPOSIT_WALLET_IMPLEMENTATION)
        .context("Deposit Wallet Implementation 地址配置错误")?;

    // abi.encode(address factory, bytes32 walletId)，walletId = bytes32(owner)。
    let mut wallet_id = [0_u8; 32];
    wallet_id[12..].copy_from_slice(owner.as_slice());
    let mut args = Vec::with_capacity(64);
    args.extend_from_slice(&[0_u8; 12]);
    args.extend_from_slice(factory.as_slice());
    args.extend_from_slice(&wallet_id);

    let salt = keccak256(&args);
    let bytecode_hash = init_code_hash_erc1967(implementation, &args)?;
    let mut preimage = Vec::with_capacity(85);
    preimage.push(0xff);
    preimage.extend_from_slice(factory.as_slice());
    preimage.extend_from_slice(salt.as_slice());
    preimage.extend_from_slice(bytecode_hash.as_slice());
    let hash = keccak256(preimage);
    Ok(Address::from_slice(&hash.as_slice()[12..]))
}

/// 复刻 Solady LibClone.initCodeHashERC1967(implementation, args)。
fn init_code_hash_erc1967(implementation: Address, args: &[u8]) -> Result<[u8; 32]> {
    let combined = ERC1967_PREFIX + ((args.len() as u128) << 56);
    let combined_bytes = combined.to_be_bytes();
    let mut code = Vec::with_capacity(10 + 20 + 2 + 32 + 32 + args.len());
    code.extend_from_slice(&combined_bytes[6..]);
    code.extend_from_slice(implementation.as_slice());
    code.extend_from_slice(&[0x60, 0x09]);
    code.extend_from_slice(&hex::decode(ERC1967_CONST2)?);
    code.extend_from_slice(&hex::decode(ERC1967_CONST1)?);
    code.extend_from_slice(args);
    Ok(keccak256(code).into())
}

fn parse_balance_number(value: &str) -> f64 {
    value.replace(',', "").parse::<f64>().unwrap_or(0.0)
}

async fn query_contract_deployed(address: Address) -> Result<bool> {
    let rpc_url =
        env::var("POLYGON_RPC_URL").unwrap_or_else(|_| DEFAULT_POLYGON_RPC_URL.to_owned());
    let response: serde_json::Value = reqwest::Client::new()
        .post(rpc_url)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "eth_getCode",
            "params": [address.to_string(), "latest"]
        }))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    if let Some(error) = response.get("error") {
        bail!("Polygon RPC eth_getCode 失败: {error}");
    }
    let code = response
        .get("result")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("0x");
    Ok(code != "0x" && code != "0x0")
}

/// 从 owner 私钥对应地址自动推断最可能的钱包签名类型和 Polymarket 钱包地址。
pub async fn infer_polymarket_wallet(owner_address: &str) -> Result<InferredPolymarketWallet> {
    let owner = Address::from_str(owner_address).context("owner 地址非法")?;
    let mut candidates = Vec::new();
    candidates.push((0_u8, None, "IMPORTED_EOA".to_owned(), owner.to_string()));
    candidates.push((
        3_u8,
        Some(derive_deposit_wallet(owner)?),
        "IMPORTED_DEPOSIT_INFERRED".to_owned(),
        "Deposit Wallet".to_owned(),
    ));
    if let Some(proxy) = derive_proxy_wallet(owner, POLYGON) {
        candidates.push((
            1_u8,
            Some(proxy),
            "IMPORTED_PROXY_INFERRED".to_owned(),
            "Proxy Wallet".to_owned(),
        ));
    }
    if let Some(safe) = derive_safe_wallet(owner, POLYGON) {
        candidates.push((
            2_u8,
            Some(safe),
            "IMPORTED_SAFE_INFERRED".to_owned(),
            "Safe Wallet".to_owned(),
        ));
    }

    let mut best_deployed = None;
    for (signature_type, funder, deploy_state, label) in candidates.iter() {
        let address = funder
            .map(|v| v.to_string())
            .unwrap_or_else(|| owner.to_string());
        let p_usd = query_erc20_balance(&address, DEFAULT_PUSD)
            .await
            .map(|v| parse_balance_number(&v))
            .unwrap_or(0.0);
        let usdc = query_erc20_balance(&address, DEFAULT_USDC)
            .await
            .map(|v| parse_balance_number(&v))
            .unwrap_or(0.0);
        let position_value = crate::market_data::position_value(&address)
            .await
            .map(|v| parse_balance_number(&v))
            .unwrap_or(0.0);
        if p_usd > 0.0 || usdc > 0.0 || position_value > 0.0 {
            return Ok(InferredPolymarketWallet {
                address: funder.map(|v| v.to_string()),
                signature_type: *signature_type,
                deploy_state: deploy_state.clone(),
            });
        }
        if let Some(candidate) = funder {
            if best_deployed.is_none() && query_contract_deployed(*candidate).await.unwrap_or(false)
            {
                best_deployed = Some(InferredPolymarketWallet {
                    address: Some(address),
                    signature_type: *signature_type,
                    deploy_state: deploy_state.clone(),
                });
            }
        }
        let _ = label;
    }

    Ok(best_deployed.unwrap_or(InferredPolymarketWallet {
        address: Some(derive_deposit_wallet(owner)?.to_string()),
        signature_type: 3,
        deploy_state: "IMPORTED_DEPOSIT_DERIVED".to_owned(),
    }))
}

/// 加载可选的 CLOB API 凭证。
fn load_optional_credentials() -> Result<Option<Credentials>> {
    let api_key = env::var("CLOB_API_KEY")
        .ok()
        .filter(|v| !v.trim().is_empty());
    let secret = env::var("CLOB_SECRET")
        .ok()
        .filter(|v| !v.trim().is_empty());
    let passphrase = env::var("CLOB_PASS_PHRASE")
        .ok()
        .filter(|v| !v.trim().is_empty());
    match (api_key, secret, passphrase) {
        (Some(api_key), Some(secret), Some(passphrase)) => Ok(Some(Credentials::new(
            Uuid::parse_str(api_key.trim()).context("CLOB_API_KEY 不是合法 UUID")?,
            secret,
            passphrase,
        ))),
        (None, None, None) => Ok(None),
        _ => bail!("CLOB_API_KEY / CLOB_SECRET / CLOB_PASS_PHRASE 必须同时配置或同时留空"),
    }
}

/// 查询 ERC20 代币余额。
pub async fn query_erc20_balance(wallet: &str, token: &str) -> Result<String> {
    let rpc_url =
        env::var("POLYGON_RPC_URL").unwrap_or_else(|_| DEFAULT_POLYGON_RPC_URL.to_owned());
    let data = encode_balance_of(wallet)?;
    let response: serde_json::Value = reqwest::Client::new()
        .post(rpc_url).json(&json!({"jsonrpc":"2.0","id":1,"method":"eth_call","params":[{"to":token,"data":data},"latest"]}))
        .send().await?.error_for_status()?.json().await?;
    if let Some(error) = response.get("error") {
        bail!("Polygon RPC balanceOf 失败: {error}");
    }
    let result = response
        .get("result")
        .and_then(serde_json::Value::as_str)
        .context("Polygon RPC 未返回 result")?;
    format_token_units(result, 6)
}

/// 查询钱包现金余额（先 CLOB，失败回退 pUSD）。
pub async fn query_wallet_cash_balance(
    wallet: &StoredWallet,
    display_address: &str,
) -> Result<String> {
    match query_clob_collateral_balance(wallet, display_address).await {
        Ok(balance) => Ok(balance),
        Err(clob_error) => query_erc20_balance(display_address, DEFAULT_PUSD)
            .await
            .with_context(|| format!("CLOB 余额读取失败，Polygon pUSD 回退也失败: {clob_error}")),
    }
}

/// 通过 CLOB API 查询抵押品余额。
async fn query_clob_collateral_balance(
    wallet: &StoredWallet,
    display_address: &str,
) -> Result<String> {
    let private_key = wallet
        .private_key
        .as_deref()
        .context("只读地址没有私钥，不能读取 CLOB 可用现金")?;
    let signer = LocalSigner::from_str(private_key)?.with_chain_id(Some(POLYGON));
    let mut first_zero: Option<Decimal> = None;
    let mut last_error: Option<anyhow::Error> = None;

    for (signature_type, funder) in balance_query_candidates(&signer, wallet, display_address) {
        match query_clob_collateral_balance_once(&signer, signature_type, funder).await {
            Ok(balance) if balance > Decimal::ZERO => {
                return Ok(format_collateral_balance(balance));
            }
            Ok(balance) => {
                first_zero.get_or_insert(balance);
            }
            Err(error) => {
                last_error = Some(error);
            }
        }
    }

    if let Some(balance) = first_zero {
        Ok(format_collateral_balance(balance))
    } else {
        Err(last_error.unwrap_or_else(|| anyhow!("没有可用的 CLOB 余额查询方式")))
    }
}

/// 单次 CLOB 余额查询尝试。
async fn query_clob_collateral_balance_once(
    signer: &(impl Signer + Clone + Send + Sync + 'static),
    signature_type: SignatureType,
    funder: Option<Address>,
) -> Result<Decimal> {
    let mut auth_builder = ClobClient::new(CLOB_HOST, clob_config_with_builder_code()?)?
        .authentication_builder(signer)
        .signature_type(signature_type);
    if let Some(funder) = funder {
        auth_builder = auth_builder.funder(funder);
    }
    let client = auth_builder.authenticate().await?;
    let response = client
        .balance_allowance(
            BalanceAllowanceRequest::builder()
                .asset_type(AssetType::Collateral)
                .signature_type(signature_type)
                .build(),
        )
        .await?;
    Ok(response.balance)
}

/// 生成余额查询候选方案列表。
fn balance_query_candidates(
    signer: &impl Signer,
    wallet: &StoredWallet,
    display_address: &str,
) -> Vec<(SignatureType, Option<Address>)> {
    let mut candidates = Vec::new();
    let mut seen = HashSet::new();
    let signer_address = signer.address();

    let mut push = |st: SignatureType, f: Option<Address>| {
        let key = format!("{st:?}:{}", f.map(|v| v.to_string()).unwrap_or_default());
        if seen.insert(key) {
            candidates.push((st, f));
        }
    };

    if let Some(raw_signature_type) = wallet.signature_type {
        if let Ok(signature_type) = signature_type_from_u8(raw_signature_type) {
            if let Ok(funder) = wallet_funder(signature_type, wallet, signer_address) {
                push(signature_type, funder);
            }
        }
    }
    if let Ok(address) = Address::from_str(display_address) {
        if address != signer_address {
            push(SignatureType::Poly1271, Some(address));
            push(SignatureType::GnosisSafe, Some(address));
            push(SignatureType::Proxy, Some(address));
        }
    }
    if let Some(pw) = wallet.polymarket_wallet.as_deref() {
        if let Ok(address) = Address::from_str(pw) {
            push(SignatureType::Poly1271, Some(address));
            push(SignatureType::GnosisSafe, Some(address));
            push(SignatureType::Proxy, Some(address));
        }
    }
    push(SignatureType::Eoa, None);
    if let Some(proxy) = derive_proxy_wallet(signer_address, POLYGON) {
        push(SignatureType::Proxy, Some(proxy));
    }
    if let Some(safe) = derive_safe_wallet(signer_address, POLYGON) {
        push(SignatureType::GnosisSafe, Some(safe));
    }
    candidates
}

/// 构建钱包详情响应。
pub async fn wallet_response(wallet: StoredWallet) -> Result<WalletResponse> {
    let display_address = wallet
        .polymarket_wallet
        .clone()
        .unwrap_or_else(|| wallet.owner_address.clone());
    let p_usd_balance = query_wallet_cash_balance(&wallet, &display_address)
        .await
        .unwrap_or_else(|_| "0.00".to_owned());
    let usdc_balance = query_erc20_balance(&display_address, DEFAULT_USDC)
        .await
        .unwrap_or_else(|_| "0.00".to_owned());
    let position_value = crate::market_data::position_value(&display_address)
        .await
        .unwrap_or_else(|_| "0.00".to_owned());

    Ok(WalletResponse {
        id: wallet.id,
        name: wallet.name,
        owner_address: wallet.owner_address,
        polymarket_wallet: wallet.polymarket_wallet,
        display_address,
        signature_type: wallet.signature_type,
        wallet_type: wallet.wallet_type,
        chain: "Polygon".to_owned(),
        p_usd_balance: p_usd_balance.clone(),
        usdc_balance,
        position_value,
        balance: p_usd_balance,
        mode: "跟单".to_owned(),
        source: wallet.source,
        deploy_state: wallet.deploy_state,
        relayer_transaction_id: wallet.relayer_transaction_id,
        created_at_local: wallet.created_at_local,
        has_private_key: wallet.private_key.is_some(),
    })
}

/// 提交 Deposit Wallet 创建请求到 Polymarket Relayer。
pub async fn submit_deposit_wallet_create(
    owner_address: &str,
) -> Result<Option<RelayerSubmitResponse>, ApiError> {
    let Some(relayer_api_key) = env::var("RELAYER_API_KEY")
        .ok()
        .filter(|v| !v.trim().is_empty())
    else {
        return Ok(None);
    };
    let relayer_api_key_address = env::var("RELAYER_API_KEY_ADDRESS").map_err(|_| {
        ApiError::bad_request("配置 RELAYER_API_KEY 后还需要 RELAYER_API_KEY_ADDRESS")
    })?;
    if !is_address(relayer_api_key_address.trim()) {
        return Err(ApiError::bad_request(
            "RELAYER_API_KEY_ADDRESS 不是合法 0x 地址",
        ));
    }
    let relayer_url =
        env::var("RELAYER_URL").unwrap_or_else(|_| "https://relayer-v2.polymarket.com".to_owned());
    let submit_url = format!("{}/submit", relayer_url.trim_end_matches('/'));
    let response = reqwest::Client::new()
        .post(submit_url)
        .header("RELAYER_API_KEY", relayer_api_key)
        .header("RELAYER_API_KEY_ADDRESS", relayer_api_key_address)
        .json(&json!({"type":"WALLET-CREATE","from":owner_address,"to":DEPOSIT_WALLET_FACTORY}))
        .send()
        .await
        .map_err(|e| ApiError::internal(anyhow!(e)))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|e| ApiError::internal(anyhow!(e)))?;
    if !status.is_success() {
        return Err(ApiError {
            status: axum::http::StatusCode::BAD_GATEWAY,
            message: format!("Polymarket relayer WALLET-CREATE 失败: {body}"),
        });
    }
    serde_json::from_str::<RelayerSubmitResponse>(&body)
        .map(Some)
        .map_err(|e| ApiError::internal(anyhow!(e).context(body)))
}

/// 通过 Polymarket Bridge API 为指定 Polymarket 钱包创建真实充值地址。
///
/// Bridge API 会返回多链充值地址，用户向这些地址转入受支持资产后，
/// Polymarket 会自动桥接并兑换为该钱包的 pUSD 余额。
pub async fn create_bridge_deposit_addresses(
    wallet: &StoredWallet,
) -> Result<BridgeDepositResponse, ApiError> {
    let polymarket_wallet = wallet
        .polymarket_wallet
        .as_deref()
        .filter(|v| is_address(v))
        .unwrap_or(wallet.owner_address.as_str())
        .to_owned();
    let bridge_url = env::var("POLYMARKET_BRIDGE_URL")
        .unwrap_or_else(|_| "https://bridge.polymarket.com".to_owned());
    let endpoint = format!("{}/deposit", bridge_url.trim_end_matches('/'));
    let response = reqwest::Client::new()
        .post(endpoint)
        .header("Content-Type", "application/json")
        .json(&json!({ "address": polymarket_wallet }))
        .send()
        .await
        .map_err(|e| ApiError::internal(anyhow!(e)))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|e| ApiError::internal(anyhow!(e)))?;
    if !status.is_success() {
        return Err(ApiError {
            status: axum::http::StatusCode::BAD_GATEWAY,
            message: format!("Polymarket Bridge 创建充值地址失败: {body}"),
        });
    }
    #[derive(serde::Deserialize)]
    struct RawBridgeDepositResponse {
        address: std::collections::BTreeMap<String, String>,
        note: Option<String>,
    }
    let raw: RawBridgeDepositResponse =
        serde_json::from_str(&body).map_err(|e| ApiError::internal(anyhow!(e).context(body)))?;
    Ok(BridgeDepositResponse {
        wallet_id: wallet.id.clone(),
        wallet_name: wallet.name.clone(),
        polymarket_wallet,
        address: raw.address,
        note: raw.note,
    })
}

/// 读取 Polymarket Bridge 当前支持的 Token/Chain 与最低充值金额。
pub async fn bridge_supported_assets() -> Result<serde_json::Value, ApiError> {
    let bridge_url = env::var("POLYMARKET_BRIDGE_URL")
        .unwrap_or_else(|_| "https://bridge.polymarket.com".to_owned());
    let endpoint = format!("{}/supported-assets", bridge_url.trim_end_matches('/'));
    let response = reqwest::Client::new()
        .get(endpoint)
        .send()
        .await
        .map_err(|e| ApiError::internal(anyhow!(e)))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|e| ApiError::internal(anyhow!(e)))?;
    if !status.is_success() {
        return Err(ApiError {
            status: axum::http::StatusCode::BAD_GATEWAY,
            message: format!("Polymarket Bridge 支持资产读取失败: {body}"),
        });
    }
    serde_json::from_str(&body).map_err(|e| ApiError::internal(anyhow!(e).context(body)))
}

/// 查询某个 Bridge 充值地址的入账处理状态。
pub async fn bridge_deposit_status(address: &str) -> Result<serde_json::Value, ApiError> {
    if address.trim().is_empty() {
        return Err(ApiError::bad_request("缺少充值地址"));
    }
    let bridge_url = env::var("POLYMARKET_BRIDGE_URL")
        .unwrap_or_else(|_| "https://bridge.polymarket.com".to_owned());
    let endpoint = format!(
        "{}/status/{}",
        bridge_url.trim_end_matches('/'),
        address.trim()
    );
    let response = reqwest::Client::new()
        .get(endpoint)
        .send()
        .await
        .map_err(|e| ApiError::internal(anyhow!(e)))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|e| ApiError::internal(anyhow!(e)))?;
    if !status.is_success() {
        return Err(ApiError {
            status: axum::http::StatusCode::BAD_GATEWAY,
            message: format!("Polymarket Bridge 状态查询失败: {body}"),
        });
    }
    serde_json::from_str(&body).map_err(|e| ApiError::internal(anyhow!(e).context(body)))
}
