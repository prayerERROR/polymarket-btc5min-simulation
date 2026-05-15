<!-- 全局登录弹层，支持 Telegram、Phantom 与 MetaMask 登录。 -->
<script setup>
import { onMounted, onUnmounted, ref } from 'vue'
import { useRouter } from 'vue-router'

const router = useRouter()
const open = ref(false)
const isLoading = ref(false)
const error = ref('')
const info = ref('')

function resetState() {
  isLoading.value = false
  error.value = ''
  info.value = ''
}

function closeModal() {
  open.value = false
  resetState()
}

function openModal() {
  open.value = true
  error.value = ''
  info.value = ''
}

async function parseJsonOrThrow(res) {
  const contentType = res.headers.get('content-type') || ''
  if (contentType.includes('application/json')) {
    return res.json()
  }
  const text = await res.text()
  const message = text.includes('<html')
    ? '登录服务当前不可用，后端返回了 HTML 错误页。'
    : text.slice(0, 140) || '登录服务返回了非 JSON 响应。'
  throw new Error(`${message}${res.status ? `（HTTP ${res.status}）` : ''}`)
}

function persistSession(data) {
  localStorage.setItem('folo_token', data.token)
  localStorage.setItem(
    'folo_user',
    JSON.stringify({
      id: data.userId,
      username: data.username,
      avatarUrl: data.avatarUrl,
      email: data.email,
      referralCode: data.referralCode,
      isAdmin: data.isAdmin,
    }),
  )
  window.dispatchEvent(
    new CustomEvent('tg-login', {
      detail: {
        userId: data.userId,
        username: data.username,
        avatarUrl: data.avatarUrl,
        email: data.email,
        referralCode: data.referralCode,
        isAdmin: data.isAdmin,
      },
    }),
  )
}

async function requestWalletNonce(provider, address) {
  const res = await fetch('/api/auth/wallet/nonce', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({
      provider,
      address,
      mode: 'login',
      inviteCode: localStorage.getItem('folo_ref_code') || undefined,
    }),
  })
  const data = await parseJsonOrThrow(res)
  if (!res.ok || !data.nonce || !data.message) {
    throw new Error(data.error || '获取钱包签名消息失败')
  }
  return data
}

function bytesToBase64(bytes) {
  let binary = ''
  const chunk = 0x8000
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.slice(i, i + chunk))
  }
  return btoa(binary)
}

async function verifyWalletLogin(payload) {
  const res = await fetch('/api/auth/wallet/verify', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({
      ...payload,
      mode: 'login',
      inviteCode: localStorage.getItem('folo_ref_code') || undefined,
    }),
  })
  const data = await parseJsonOrThrow(res)
  if (!res.ok || !data.token) {
    throw new Error(data.error || '钱包签名校验失败')
  }
  persistSession(data)
  closeModal()
  router.push('/dashboard')
}

async function connectTelegram() {
  isLoading.value = true
  error.value = ''
  info.value = ''
  try {
    const referralCode = localStorage.getItem('folo_ref_code')
    const res = await fetch('/api/auth/telegram-login/start', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ referralCode }),
    })
    const data = await parseJsonOrThrow(res)
    const botUrl = data.botUrl || data.bot_url
    if (!res.ok || !botUrl) {
      throw new Error(data.error || '无法获取 Telegram 登录链接')
    }

    const width = 600
    const height = 800
    const left = (window.screen.width - width) / 2
    const top = (window.screen.height - height) / 2
    const popup = window.open(
      botUrl,
      'telegram_login',
      `width=${width},height=${height},left=${left},top=${top},status=no,location=no,toolbar=no,menubar=no`,
    )

    if (!popup) {
      window.location.href = botUrl
      return
    }

    const timer = window.setInterval(() => {
      if (localStorage.getItem('folo_token')) {
        window.clearInterval(timer)
        popup.close()
        closeModal()
        router.push('/dashboard')
      }
      if (popup.closed) {
        window.clearInterval(timer)
        isLoading.value = false
      }
    }, 1000)
  } catch (err) {
    error.value = err.message || '登录失败'
    isLoading.value = false
  }
}

async function connectMetaMask() {
  if (!window.ethereum) {
    error.value = '未检测到 MetaMask，请先安装或打开 MetaMask 扩展。'
    return
  }

  isLoading.value = true
  error.value = ''
  info.value = ''
  try {
    const accounts = await window.ethereum.request({ method: 'eth_requestAccounts' })
    const address = accounts?.[0]
    if (!address) {
      throw new Error('MetaMask 未返回可用地址')
    }

    const { nonce, message, address: normalizedAddress } = await requestWalletNonce('wallet_evm', address)
    const signature = await window.ethereum.request({
      method: 'personal_sign',
      params: [message, address],
    })

    await verifyWalletLogin({
      provider: 'wallet_evm',
      address: normalizedAddress,
      nonce,
      signature,
      displayName: `MetaMask ${address.slice(0, 6)}...${address.slice(-4)}`,
    })
  } catch (err) {
    error.value = err.message || 'MetaMask 登录失败'
  } finally {
    isLoading.value = false
  }
}

async function connectPhantom() {
  const provider = window.phantom?.solana
  if (!provider?.isPhantom) {
    error.value = '未检测到 Phantom，请先安装或打开 Phantom 钱包扩展。'
    return
  }

  isLoading.value = true
  error.value = ''
  info.value = ''
  try {
    const connection = await provider.connect()
    const address = connection?.publicKey?.toString?.() || provider.publicKey?.toString?.()
    if (!address) {
      throw new Error('Phantom 未返回可用地址')
    }

    const { nonce, message, address: normalizedAddress } = await requestWalletNonce('wallet_solana', address)
    const encodedMessage = new TextEncoder().encode(message)
    const signed = await provider.signMessage(encodedMessage, 'utf8')
    const signatureBytes = signed?.signature || signed
    if (!signatureBytes) {
      throw new Error('Phantom 未返回签名结果')
    }

    await verifyWalletLogin({
      provider: 'wallet_solana',
      address: normalizedAddress,
      nonce,
      signature: bytesToBase64(signatureBytes),
      displayName: `Phantom ${address.slice(0, 4)}...${address.slice(-4)}`,
    })
  } catch (err) {
    error.value = err.message || 'Phantom 登录失败'
  } finally {
    isLoading.value = false
  }
}

function handleOpenEvent(event) {
  openModal(event.detail || {})
}

onMounted(() => {
  window.addEventListener('folo-open-auth-modal', handleOpenEvent)
})

onUnmounted(() => {
  window.removeEventListener('folo-open-auth-modal', handleOpenEvent)
})
</script>

<template>
  <div v-if="open" class="auth-modal-backdrop" @click.self="closeModal">
    <div class="auth-modal">
      <button type="button" class="auth-modal__close" @click="closeModal" aria-label="关闭">×</button>

      <div class="auth-modal__header">
        <h2>欢迎来到 Folo bot</h2>
        <p>选择 Telegram、Phantom 或 MetaMask 继续。</p>
      </div>

      <button type="button" class="auth-provider-primary" :disabled="isLoading" @click="connectTelegram">
        <img src="https://upload.wikimedia.org/wikipedia/commons/8/82/Telegram_logo.svg" class="auth-provider-logo" alt="Telegram" />
        <span>使用 Telegram 登录</span>
      </button>

      <div class="auth-modal__divider"><span>OR</span></div>

      <div class="auth-provider-grid">
        <button type="button" class="auth-provider-card" :disabled="isLoading" @click="connectPhantom">
          <img src="/phantom-logo.svg" class="auth-provider-logo" alt="Phantom" />
          <span>Phantom</span>
        </button>
        <button type="button" class="auth-provider-card" :disabled="isLoading" @click="connectMetaMask">
          <img src="https://upload.wikimedia.org/wikipedia/commons/3/36/MetaMask_Fox.svg" class="auth-provider-logo" alt="MetaMask" />
          <span>MetaMask</span>
        </button>
      </div>

      <p v-if="info" class="auth-modal__info">{{ info }}</p>
      <p v-if="error" class="auth-modal__error">{{ error }}</p>

      <div class="auth-modal__footer">
        <span>服务条款</span>
        <span>|</span>
        <span>隐私政策</span>
      </div>
    </div>
  </div>
</template>

<style scoped>
.auth-modal-backdrop {
  position: fixed;
  inset: 0;
  z-index: 120;
  display: grid;
  place-items: center;
  background: rgba(0, 0, 0, 0.78);
  backdrop-filter: blur(10px);
}

.auth-modal {
  position: relative;
  width: min(480px, calc(100vw - 32px));
  padding: 40px 28px 24px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 20px;
  background: #1f1f1f;
  color: #f5f5f5;
}

.auth-modal__close {
  position: absolute;
  top: 14px;
  right: 14px;
  width: 32px;
  height: 32px;
  border: none;
  background: transparent;
  color: rgba(255, 255, 255, 0.6);
  font-size: 32px;
  line-height: 1;
  cursor: pointer;
}

.auth-modal__header h2 {
  font-size: 34px;
  line-height: 1.2;
  font-weight: 700;
  text-align: center;
  margin: 0;
}

.auth-modal__header p {
  margin: 10px 0 26px;
  color: rgba(255, 255, 255, 0.5);
  font-size: 15px;
  text-align: center;
}

.auth-provider-primary {
  width: 100%;
  min-height: 58px;
  border: none;
  border-radius: 14px;
  background: #2b8df0;
  color: #ffffff;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 14px;
  font-size: 16px;
  font-weight: 700;
  cursor: pointer;
}

.auth-provider-primary:disabled,
.auth-provider-card:disabled {
  opacity: 0.6;
  cursor: not-allowed;
}

.auth-modal__divider {
  margin: 20px 0 14px;
  display: grid;
  grid-template-columns: 1fr auto 1fr;
  align-items: center;
  gap: 16px;
  color: rgba(255, 255, 255, 0.3);
  font-size: 13px;
}

.auth-modal__divider::before,
.auth-modal__divider::after {
  content: '';
  height: 1px;
  background: rgba(255, 255, 255, 0.08);
}

.auth-provider-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px;
}

.auth-provider-card {
  min-height: 100px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 14px;
  background: #242424;
  color: #f5f5f5;
  display: grid;
  place-items: center;
  gap: 10px;
  padding: 12px;
  font-size: 14px;
  cursor: pointer;
}

.auth-provider-primary:hover:not(:disabled),
.auth-provider-card:hover:not(:disabled) {
  border-color: rgba(129, 214, 156, 0.4);
  filter: brightness(1.08);
}

.auth-provider-logo {
  width: 40px;
  height: 40px;
  object-fit: contain;
}

.auth-modal__info,
.auth-modal__error {
  margin-top: 12px;
  font-size: 13px;
  line-height: 1.5;
}

.auth-modal__info {
  color: #c7f0d3;
}

.auth-modal__error {
  color: #fca5a5;
}

.auth-modal__footer {
  margin-top: 20px;
  display: flex;
  justify-content: center;
  gap: 10px;
  color: rgba(255, 255, 255, 0.28);
  font-size: 13px;
}

@media (max-width: 520px) {
  .auth-modal {
    padding: 24px 20px 20px;
  }

  .auth-modal__header h2 {
    font-size: 28px;
  }

  .auth-provider-grid {
    gap: 10px;
  }

  .auth-provider-card {
    min-height: 90px;
  }
}
</style>
