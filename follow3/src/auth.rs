use axum::Json;
use base64::Engine;
use axum::http::request::Parts;
use chrono::{Duration, Utc};
use ed25519_dalek::{Signature as Ed25519Signature, Verifier, VerifyingKey};
use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation, decode, encode};
use lettre::message::Mailbox;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use rand::Rng;
use secp256k1::ecdsa::RecoverableSignature;
use secp256k1::{Message as SecpMessage, PublicKey, Secp256k1};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sha3::Keccak256;
use std::env;

use crate::db;
use crate::types::ApiError;

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: u64,
    pub tg_id: i64,
    pub is_admin: bool,
    pub exp: usize,
}

#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub id: u64,
    pub is_admin: bool,
}

impl<S> axum::extract::FromRequestParts<S> for CurrentUser
where
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let auth_header = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|header| header.to_str().ok());

        let token = match auth_header {
            Some(auth_header) if auth_header.starts_with("Bearer ") => {
                auth_header.trim_start_matches("Bearer ")
            }
            _ => return Err(ApiError::unauthorized("未登录")),
        };

        let token_data = decode::<Claims>(
            token,
            &DecodingKey::from_secret(jwt_secret().as_bytes()),
            &Validation::default(),
        )
        .map_err(|_| ApiError::unauthorized("无效或过期的登录状态"))?;

        if token_data.claims.sub != 0 {
            let user = db::auth_user_by_id(token_data.claims.sub)
                .await
                .map_err(ApiError::internal)?
                .ok_or_else(|| ApiError::unauthorized("用户不存在"))?;
            if user.status != "active" {
                return Err(ApiError::unauthorized("账号已被封禁，请联系管理员"));
            }
        }

        Ok(CurrentUser {
            id: token_data.claims.sub,
            is_admin: token_data.claims.is_admin,
        })
    }
}

fn jwt_secret() -> String {
    env::var("JWT_SECRET").unwrap_or_else(|_| "limebot-referral-secret-2026".to_owned())
}

pub fn create_jwt(user_id: u64, tg_id: i64, is_admin: bool) -> Result<String, ApiError> {
    let exp = Utc::now()
        .checked_add_signed(Duration::days(30))
        .expect("valid timestamp")
        .timestamp() as usize;
    let claims = Claims {
        sub: user_id,
        tg_id,
        is_admin,
        exp,
    };
    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(jwt_secret().as_bytes()),
    )
    .map_err(|e| ApiError::internal(anyhow::anyhow!("JWT error: {e}")))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartLoginResponse {
    pub bot_url: String,
    pub nonce: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct LoginSuccessResponse {
    ok: bool,
    token: String,
    user_id: u64,
    username: String,
    avatar_url: Option<String>,
    email: Option<String>,
    is_admin: bool,
    referral_code: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartLoginRequest {
    pub referral_code: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompleteLoginRequest {
    pub token: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailCodeRequest {
    pub email: String,
    pub mode: Option<String>,
    pub invite_code: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailVerifyRequest {
    pub email: String,
    pub code: String,
    pub mode: Option<String>,
    pub invite_code: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletNonceRequest {
    pub provider: String,
    pub address: String,
    pub mode: Option<String>,
    pub invite_code: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletNonceResponse {
    pub ok: bool,
    pub provider: String,
    pub address: String,
    pub nonce: String,
    pub message: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletVerifyRequest {
    pub provider: String,
    pub address: String,
    pub nonce: String,
    pub signature: String,
    pub mode: Option<String>,
    pub invite_code: Option<String>,
    pub display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminLoginRequest {
    pub username: String,
    pub password: String,
}

fn normalized_email(raw: &str) -> Result<String, ApiError> {
    let email = raw.trim().to_ascii_lowercase();
    if email.is_empty() {
        return Err(ApiError::bad_request("请输入邮箱"));
    }
    if !email.contains('@') || email.starts_with('@') || email.ends_with('@') {
        return Err(ApiError::bad_request("邮箱格式不正确"));
    }
    Ok(email)
}

fn normalized_mode(mode: Option<&str>) -> &'static str {
    match mode.unwrap_or("login").trim().to_ascii_lowercase().as_str() {
        "register" => "register",
        _ => "login",
    }
}

fn generate_nonce(len: usize) -> String {
    let mut rng = rand::thread_rng();
    let chars: Vec<char> = "abcdefghjkmnpqrstuvwxyz23456789".chars().collect();
    (0..len)
        .map(|_| chars[rng.gen_range(0..chars.len())])
        .collect()
}

fn generate_email_code() -> String {
    let mut rng = rand::thread_rng();
    format!("{:06}", rng.gen_range(0..1_000_000))
}

fn hash_code(email: &str, purpose: &str, code: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(email.as_bytes());
    hasher.update(b":");
    hasher.update(purpose.as_bytes());
    hasher.update(b":");
    hasher.update(code.as_bytes());
    format!("{:x}", hasher.finalize())
}

fn display_name_from_email(email: &str) -> String {
    email
        .split('@')
        .next()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("user")
        .to_owned()
}

fn display_name_from_wallet(address: &str) -> String {
    if address.len() > 12 {
        format!("wallet-{}...{}", &address[..6], &address[address.len() - 4..])
    } else {
        format!("wallet-{address}")
    }
}

fn wallet_avatar_url(address: &str) -> String {
    let hash = address
        .bytes()
        .fold(0_u32, |acc, byte| acc.wrapping_mul(31).wrapping_add(byte as u32));
    format!("/p{}.png", hash % 15 + 1)
}

fn normalize_wallet_provider(provider: &str) -> Result<&'static str, ApiError> {
    match provider.trim().to_ascii_lowercase().as_str() {
        "wallet_evm" | "metamask" => Ok("wallet_evm"),
        "wallet_solana" | "phantom" => Ok("wallet_solana"),
        _ => Err(ApiError::bad_request("暂不支持该钱包登录方式")),
    }
}

fn normalize_wallet_address(provider: &str, address: &str) -> Result<String, ApiError> {
    let trimmed = address.trim();
    if trimmed.is_empty() {
        return Err(ApiError::bad_request("钱包地址不能为空"));
    }

    match provider {
        "wallet_evm" => {
            if !trimmed.starts_with("0x") || trimmed.len() != 42 || !trimmed[2..].chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(ApiError::bad_request("MetaMask 地址格式不正确"));
            }
            Ok(trimmed.to_ascii_lowercase())
        }
        "wallet_solana" => {
            let decoded = bs58::decode(trimmed)
                .into_vec()
                .map_err(|_| ApiError::bad_request("Phantom 地址格式不正确"))?;
            if decoded.len() != 32 {
                return Err(ApiError::bad_request("Phantom 地址长度不正确"));
            }
            Ok(trimmed.to_owned())
        }
        _ => Err(ApiError::bad_request("暂不支持该钱包登录方式")),
    }
}

fn wallet_message(provider: &str, address: &str, mode: &str, nonce: &str) -> String {
    let provider_label = if provider == "wallet_evm" {
        "MetaMask / EVM"
    } else {
        "Phantom / Solana"
    };
    let mode_label = if mode == "register" { "注册" } else { "登录" };
    format!(
        "Welcome to Folo\n\n操作: {mode_label}\nProvider: {provider_label}\nAddress: {address}\nNonce: {nonce}\n\n请签名确认本次账户认证。本操作不会发起链上交易。"
    )
}

fn verify_evm_signature(address: &str, message: &str, signature_hex: &str) -> Result<(), ApiError> {
    let signature = signature_hex.trim();
    let signature = signature.strip_prefix("0x").unwrap_or(signature);
    let bytes = hex::decode(signature).map_err(|_| ApiError::bad_request("MetaMask 签名格式不正确"))?;
    if bytes.len() != 65 {
        return Err(ApiError::bad_request("MetaMask 签名长度不正确"));
    }

    let v = match bytes[64] {
        27 | 28 => bytes[64] - 27,
        0 | 1 => bytes[64],
        value => return Err(ApiError::bad_request(format!("MetaMask 恢复位无效: {value}"))),
    };

    let digest = {
        let prefix = format!("\x19Ethereum Signed Message:\n{}", message.len());
        let mut hasher = Keccak256::new();
        hasher.update(prefix.as_bytes());
        hasher.update(message.as_bytes());
        let result = hasher.finalize();
        let mut out = [0u8; 32];
        out.copy_from_slice(&result);
        out
    };

    let secp = Secp256k1::new();
    let message = SecpMessage::from_digest(digest);
    let recovery_id = secp256k1::ecdsa::RecoveryId::try_from(v as i32)
        .map_err(|_| ApiError::bad_request("MetaMask 恢复位无效"))?;
    let sig = RecoverableSignature::from_compact(&bytes[..64], recovery_id)
        .map_err(|_| ApiError::bad_request("MetaMask 签名无法解析"))?;
    let public_key = secp
        .recover_ecdsa(message, &sig)
        .map_err(|_| ApiError::bad_request("MetaMask 验签失败"))?;

    let recovered = evm_address_from_public_key(&public_key);
    if recovered != address {
        return Err(ApiError::bad_request("MetaMask 签名地址与当前账户不一致"));
    }
    Ok(())
}

fn evm_address_from_public_key(public_key: &PublicKey) -> String {
    let uncompressed = public_key.serialize_uncompressed();
    let mut hasher = Keccak256::new();
    hasher.update(&uncompressed[1..]);
    let digest = hasher.finalize();
    format!("0x{}", hex::encode(&digest[12..]))
}

fn verify_solana_signature(address: &str, message: &str, signature_base64: &str) -> Result<(), ApiError> {
    let public_key = bs58::decode(address)
        .into_vec()
        .map_err(|_| ApiError::bad_request("Phantom 地址格式不正确"))?;
    let public_key: [u8; 32] = public_key
        .try_into()
        .map_err(|_| ApiError::bad_request("Phantom 地址长度不正确"))?;

    let signature = base64::engine::general_purpose::STANDARD
        .decode(signature_base64.trim())
        .map_err(|_| ApiError::bad_request("Phantom 签名格式不正确"))?;
    let signature = Ed25519Signature::from_slice(&signature)
        .map_err(|_| ApiError::bad_request("Phantom 签名长度不正确"))?;
    let verifying_key = VerifyingKey::from_bytes(&public_key)
        .map_err(|_| ApiError::bad_request("Phantom 公钥无效"))?;
    verifying_key
        .verify(message.as_bytes(), &signature)
        .map_err(|_| ApiError::bad_request("Phantom 验签失败"))?;
    Ok(())
}

/// 根据 provider 分发到 EVM / Solana 的签名校验逻辑。
fn verify_wallet_signature(
    provider: &str,
    address: &str,
    message: &str,
    signature: &str,
) -> Result<(), ApiError> {
    match provider {
        "wallet_evm" => verify_evm_signature(address, message, signature),
        "wallet_solana" => verify_solana_signature(address, message, signature),
        _ => Err(ApiError::bad_request("暂不支持该钱包登录方式")),
    }
}

fn email_subject(mode: &str) -> &'static str {
    if mode == "register" {
        "Folo 注册验证码"
    } else {
        "Folo 登录验证码"
    }
}

fn email_text(mode: &str, code: &str) -> String {
    let action = if mode == "register" {
        "注册"
    } else {
        "登录"
    };
    format!(
        "你的 Folo {action}验证码是：{code}\n\n10 分钟内有效，请不要把验证码发给别人。"
    )
}

/// 发送验证码邮件；如果未配置 SMTP，则在开发模式返回 debugCode 方便联调。
async fn send_email_code(email: &str, mode: &str, code: &str) -> Result<Option<String>, ApiError> {
    let smtp_host = env::var("SMTP_HOST").ok();
    let smtp_user = env::var("SMTP_USERNAME").ok();
    let smtp_pass = env::var("SMTP_PASSWORD").ok();
    let smtp_from = env::var("SMTP_FROM_EMAIL").ok();
    let app_env = env::var("APP_ENV").unwrap_or_else(|_| "development".to_owned());

    let Some(host) = smtp_host else {
        if app_env == "production" {
            return Err(ApiError::internal(anyhow::anyhow!(
                "未配置 SMTP_HOST，无法发送邮箱验证码"
            )));
        }
        return Ok(Some(code.to_owned()));
    };

    let from = smtp_from.unwrap_or_else(|| "noreply@folo.fun".to_owned());
    let from_mailbox: Mailbox = from
        .parse()
        .map_err(|e| ApiError::internal(anyhow::anyhow!("发件邮箱格式错误: {e}")))?;
    let to_mailbox: Mailbox = email
        .parse()
        .map_err(|e| ApiError::bad_request(format!("收件邮箱格式错误: {e}")))?;

    let message = Message::builder()
        .from(from_mailbox)
        .to(to_mailbox)
        .subject(email_subject(mode))
        .body(email_text(mode, code))
        .map_err(|e| ApiError::internal(anyhow::anyhow!("构建邮件失败: {e}")))?;

    let port = env::var("SMTP_PORT")
        .ok()
        .and_then(|v| v.parse::<u16>().ok())
        .unwrap_or(587);

    let mut builder = AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&host)
        .map_err(|e| ApiError::internal(anyhow::anyhow!("SMTP 配置失败: {e}")))?
        .port(port);

    if let (Some(username), Some(password)) = (smtp_user, smtp_pass) {
        builder = builder.credentials(lettre::transport::smtp::authentication::Credentials::new(
            username, password,
        ));
    }

    builder
        .build()
        .send(message)
        .await
        .map_err(|e| ApiError::internal(anyhow::anyhow!("发送验证码邮件失败: {e}")))?;

    Ok(None)
}

async fn login_success_response(user_id: u64, telegram_id: i64) -> Result<LoginSuccessResponse, ApiError> {
    let user = db::auth_user_by_id(user_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::unauthorized("用户不存在"))?;
    if user.status != "active" {
        return Err(ApiError::unauthorized("账号已被封禁，请联系管理员"));
    }
    let token = create_jwt(user.id, telegram_id, user.is_admin)?;
    Ok(LoginSuccessResponse {
        ok: true,
        token,
        user_id: user.id,
        username: user.display_name,
        avatar_url: user.photo_url,
        email: user.email,
        is_admin: user.is_admin,
        referral_code: user.referral_code,
    })
}

pub async fn admin_login(Json(req): Json<AdminLoginRequest>) -> Result<Json<Value>, ApiError> {
    let username = env::var("FOLO_ADMIN_USERNAME").unwrap_or_else(|_| "folobot".to_owned());
    let password = env::var("FOLO_ADMIN_PASSWORD").unwrap_or_else(|_| "change-me".to_owned());
    if req.username.trim() != username || req.password != password {
        return Err(ApiError::unauthorized("管理员账号或密码错误"));
    }
    let token = create_jwt(0, 0, true)?;
    Ok(Json(json!({
        "ok": true,
        "token": token,
        "username": username,
        "isAdmin": true
    })))
}

/// 通过 Telegram Deep Link 创建一条待登录会话。
pub async fn start(Json(req): Json<StartLoginRequest>) -> Result<Json<StartLoginResponse>, ApiError> {
    let bot_username = env::var("BOT_USERNAME").unwrap_or_else(|_| "folo_fun_bot".to_owned());
    let nonce = generate_nonce(24);
    let ref_code = req.referral_code.as_deref().map(str::trim).filter(|v| !v.is_empty());

    let pool = db::pool().await.map_err(ApiError::internal)?;
    sqlx::query(
        "INSERT INTO limebot_telegram_login_sessions (nonce, referral_code, expires_at) VALUES (?, ?, DATE_ADD(NOW(), INTERVAL 10 MINUTE))",
    )
    .bind(&nonce)
    .bind(ref_code)
    .execute(pool)
    .await
    .map_err(|e| ApiError::internal(anyhow::Error::from(e)))?;

    Ok(Json(StartLoginResponse {
        bot_url: format!("https://t.me/{}?start=login_{}", bot_username, nonce),
        nonce,
    }))
}

/// 完成 Telegram 登录回调，签发 JWT。
pub async fn complete(Json(req): Json<CompleteLoginRequest>) -> Result<Json<Value>, ApiError> {
    let pool = db::pool().await.map_err(ApiError::internal)?;
    let session = sqlx::query_as::<_, (u64, i64, Option<String>)>(
        "SELECT id, telegram_id, referral_code FROM limebot_telegram_login_sessions WHERE nonce = ? AND status = 'pending' AND expires_at > NOW()",
    )
    .bind(&req.token)
    .fetch_optional(pool)
    .await
    .map_err(|e| ApiError::internal(anyhow::Error::from(e)))?;

    let (session_id, telegram_id, ref_code) =
        session.ok_or_else(|| ApiError::bad_request("无效或已过期的登录令牌"))?;
    if telegram_id == 0 {
        return Err(ApiError::bad_request("等待 Telegram 授权中"));
    }

    sqlx::query("UPDATE limebot_telegram_login_sessions SET status = 'used' WHERE id = ?")
        .bind(session_id)
        .execute(pool)
        .await
        .map_err(|e| ApiError::internal(anyhow::Error::from(e)))?;

    let user = db::auth_user_by_tg_id(telegram_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::unauthorized("用户不存在，请先完成注册"))?;

    // If there's a referral code in the session, bind it to the user if they don't have an inviter yet.
    if let Some(code) = ref_code {
        let _ = crate::referral::bind_inviter_for_registered_user(user.id, &code).await;
    }

    db::touch_last_login(user.id).await.map_err(ApiError::internal)?;
    let response = login_success_response(user.id, telegram_id).await?;
    Ok(Json(json!(response)))
}

/// 发送邮箱验证码；登录要求邮箱已存在，注册要求邮箱未被占用。
pub async fn request_email_code(Json(req): Json<EmailCodeRequest>) -> Result<Json<Value>, ApiError> {
    let email = normalized_email(&req.email)?;
    let mode = normalized_mode(req.mode.as_deref());
    let invite_code = req.invite_code.as_deref().map(str::trim).filter(|v| !v.is_empty());
    let existing_user = db::auth_user_by_provider("email", &email)
        .await
        .map_err(ApiError::internal)?;

    match mode {
        "register" if existing_user.is_some() => {
            return Err(ApiError::bad_request("该邮箱已经注册，请直接登录"));
        }
        "login" if existing_user.is_none() => {
            return Err(ApiError::bad_request("该邮箱尚未注册，请先注册"));
        }
        _ => {}
    }

    if let Some(code) = invite_code {
        let inviter = db::referral_user_by_code(code)
            .await
            .map_err(ApiError::internal)?;
        if inviter.is_none() {
            return Err(ApiError::bad_request("邀请码不存在"));
        }
    }

    let code = generate_email_code();
    let code_hash = hash_code(&email, mode, &code);
    db::save_email_verification_code(&email, mode, &code_hash, invite_code)
        .await
        .map_err(ApiError::internal)?;

    let debug_code = send_email_code(&email, mode, &code).await?;
    Ok(Json(json!({
        "ok": true,
        "sent": true,
        "debugCode": debug_code,
        "mode": mode,
        "email": email
    })))
}

/// 校验邮箱验证码，自动完成注册或登录。
pub async fn verify_email_code(Json(req): Json<EmailVerifyRequest>) -> Result<Json<Value>, ApiError> {
    let email = normalized_email(&req.email)?;
    let mode = normalized_mode(req.mode.as_deref());
    let code = req.code.trim();
    if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
        return Err(ApiError::bad_request("请输入 6 位数字验证码"));
    }

    let code_hash = hash_code(&email, mode, code);
    let verification = db::consume_email_verification_code(&email, mode, &code_hash)
        .await
        .map_err(ApiError::internal)?;
    let Some(verification) = verification else {
        return Err(ApiError::bad_request("验证码无效或已过期"));
    };

    let final_invite_code = req
        .invite_code
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToOwned::to_owned)
        .or(verification.invite_code);

    let user = match db::auth_user_by_provider("email", &email)
        .await
        .map_err(ApiError::internal)?
    {
        Some(user) => {
            db::touch_last_login(user.id).await.map_err(ApiError::internal)?;
            user
        }
        None => {
            if mode != "register" {
                return Err(ApiError::bad_request("该邮箱尚未注册"));
            }
            let created = db::create_email_user(&email, &display_name_from_email(&email))
                .await
                .map_err(ApiError::internal)?;
            if let Some(code) = final_invite_code {
                let _ = crate::referral::bind_inviter_for_registered_user(created.id, &code).await;
            }
            created
        }
    };

    let response = login_success_response(user.id, 0).await?;
    Ok(Json(json!(response)))
}

/// 创建一条钱包签名登录 nonce，并返回给前端用于 MetaMask / Phantom 签名。
pub async fn request_wallet_nonce(Json(req): Json<WalletNonceRequest>) -> Result<Json<Value>, ApiError> {
    let provider = normalize_wallet_provider(&req.provider)?;
    let address = normalize_wallet_address(provider, &req.address)?;
    let mode = normalized_mode(req.mode.as_deref());
    let invite_code = req.invite_code.as_deref().map(str::trim).filter(|v| !v.is_empty());
    let existing_user = db::auth_user_by_provider(provider, &address)
        .await
        .map_err(ApiError::internal)?;

    /* Relaxed: Allow automatic registration during login and vice versa for a better UX */
    /*
    match mode {
        "register" if existing_user.is_some() => {
            return Err(ApiError::bad_request("该钱包已经注册，请直接登录"));
        }
        "login" if existing_user.is_none() => {
            return Err(ApiError::bad_request("该钱包尚未注册，请先注册"));
        }
        _ => {}
    }
    */

    if let Some(code) = invite_code {
        let inviter = db::referral_user_by_code(code)
            .await
            .map_err(ApiError::internal)?;
        if inviter.is_none() {
            return Err(ApiError::bad_request("邀请码不存在"));
        }
    }

    let nonce = generate_nonce(24);
    db::save_wallet_login_nonce(provider, &address, &nonce, mode, invite_code)
        .await
        .map_err(ApiError::internal)?;

    Ok(Json(json!(WalletNonceResponse {
        ok: true,
        provider: provider.to_owned(),
        address: address.clone(),
        nonce: nonce.clone(),
        message: wallet_message(provider, &address, mode, &nonce),
    })))
}

/// 完成钱包签名登录；验签通过后自动执行注册或登录，并签发 JWT。
pub async fn verify_wallet_signature_login(
    Json(req): Json<WalletVerifyRequest>,
) -> Result<Json<Value>, ApiError> {
    let provider = normalize_wallet_provider(&req.provider)?;
    let address = normalize_wallet_address(provider, &req.address)?;
    let mode = normalized_mode(req.mode.as_deref());
    let nonce = req.nonce.trim();
    if nonce.is_empty() {
        return Err(ApiError::bad_request("缺少登录 nonce"));
    }

    let consumed = db::consume_wallet_login_nonce(provider, &address, nonce, mode)
        .await
        .map_err(ApiError::internal)?;
    let Some(consumed) = consumed else {
        return Err(ApiError::bad_request("登录请求已失效，请重新发起签名"));
    };

    let message = wallet_message(provider, &address, mode, nonce);
    verify_wallet_signature(provider, &address, &message, &req.signature)?;

    let final_invite_code = req
        .invite_code
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToOwned::to_owned)
        .or(consumed.invite_code);

    let user = match db::auth_user_by_provider(provider, &address)
        .await
        .map_err(ApiError::internal)?
    {
        Some(user) => {
            // If user exists, just log them in regardless of mode
            db::touch_last_login(user.id).await.map_err(ApiError::internal)?;
            let avatar_url = wallet_avatar_url(&address);
            db::update_user_wallet_address(user.id, &address, Some(avatar_url.as_str()))
                .await
                .map_err(ApiError::internal)?;
            if let Some(code) = final_invite_code.as_deref() {
                let _ = crate::referral::bind_inviter_for_registered_user(user.id, code).await;
            }
            user
        }
        None => {
            // If user doesn't exist, create them regardless of mode (automatic registration)
            let display_name = req
                .display_name
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| display_name_from_wallet(&address));
            let created = db::create_wallet_user(provider, &address, &display_name, &address)
                .await
                .map_err(ApiError::internal)?;
            if let Some(code) = final_invite_code {
                let _ = crate::referral::bind_inviter_for_registered_user(created.id, &code).await;
            }
            created
        }
    };

    let response = login_success_response(user.id, 0).await?;
    Ok(Json(json!(response)))
}
