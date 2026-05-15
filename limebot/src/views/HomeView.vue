<script setup>
import { ref, onMounted } from 'vue'
import { useRouter } from 'vue-router'

const router = useRouter()
const isLoading = ref(false)
const error = ref('')

onMounted(() => {
  const urlParams = new URLSearchParams(window.location.search)
  const refCode = urlParams.get('ref')
  if (refCode) {
    localStorage.setItem('folo_ref_code', refCode)
  }

  if (localStorage.getItem('folo_token')) {
    router.replace('/dashboard')
  }
})

async function handleLogin() {
  isLoading.value = true
  error.value = ''
  try {
    const referralCode = localStorage.getItem('folo_ref_code')
    const res = await fetch('/api/auth/telegram-login/start', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ referralCode }),
    })
    const data = await res.json()
    if (res.ok && data.botUrl) {
      const width = 600
      const height = 800
      const left = (window.screen.width - width) / 2
      const top = (window.screen.height - height) / 2
      const popup = window.open(
        data.botUrl,
        'telegram_login',
        `width=${width},height=${height},left=${left},top=${top},status=no,location=no,toolbar=no,menubar=no`,
      )

      if (!popup) {
        window.location.href = data.botUrl
        return
      }

      const checkLogin = setInterval(() => {
        if (localStorage.getItem('folo_token')) {
          clearInterval(checkLogin)
          popup.close()
          router.replace('/dashboard')
        }
        if (popup.closed) {
          clearInterval(checkLogin)
          isLoading.value = false
        }
      }, 1000)
    } else {
      error.value = '无法获取登录链接'
    }
  } catch (err) {
    error.value = err.message || '网络错误'
  }
}
</script>

<template>
  <div class="landing-page">
    <div class="landing-bg">
      <div class="glow glow-1"></div>
      <div class="glow glow-2"></div>
      <div class="grid-overlay"></div>
    </div>

    <div class="landing-content">
      <div class="glass-card">
        <div class="logo-area">
          <img src="/folo2.png" alt="Folo" class="landing-logo" />
          <div class="brand-text">
            <span class="brand-name">Folo</span>
            <span class="brand-tagline">COPY CONSOLE</span>
          </div>
        </div>

        <h1 class="hero-title">
          复制交易，<br />
          从未如此简单。
        </h1>
        <p class="hero-desc">连接 Telegram，开启你的自动化跟单之旅。毫秒级响应，全自动执行。</p>

        <div class="login-action">
          <button class="login-btn" @click="handleLogin" :disabled="isLoading">
            <span v-if="!isLoading">连接 Telegram</span>
            <div v-else class="loader"></div>
          </button>
          <p v-if="error" class="login-error">{{ error }}</p>
        </div>

        <div class="features-mini">
          <div class="f-item"><span>⚡</span> 极速跟单</div>
          <div class="f-item"><span>🛡️</span> 安全稳定</div>
          <div class="f-item"><span>📊</span> 实时盈亏</div>
        </div>
      </div>
    </div>

    <footer class="landing-footer">
      <p>&copy; 2026 Folo. All rights reserved.</p>
    </footer>
  </div>
</template>

<style scoped>
.landing-page {
  position: relative;
  min-height: 100vh;
  width: 100%;
  background: #020403;
  color: #fff;
  overflow: hidden;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
}

/* Background Effects */
.landing-bg {
  position: absolute;
  inset: 0;
  z-index: 0;
}

.glow {
  position: absolute;
  width: 600px;
  height: 600px;
  border-radius: 50%;
  filter: blur(120px);
  opacity: 0.15;
}

.glow-1 {
  background: var(--primary);
  top: -100px;
  left: -100px;
  animation: float 20s infinite alternate;
}

.glow-2 {
  background: #2dd993;
  bottom: -100px;
  right: -100px;
  animation: float 25s infinite alternate-reverse;
}

.grid-overlay {
  position: absolute;
  inset: 0;
  background-image: linear-gradient(rgba(255, 255, 255, 0.03) 1px, transparent 1px),
    linear-gradient(90deg, rgba(255, 255, 255, 0.03) 1px, transparent 1px);
  background-size: 50px 50px;
  mask-image: radial-gradient(circle at center, black, transparent 80%);
}

@keyframes float {
  from { transform: translate(0, 0); }
  to { transform: translate(100px, 100px); }
}

/* Content */
.landing-content {
  position: relative;
  z-index: 10;
  width: 100%;
  max-width: 500px;
  padding: 20px;
}

.glass-card {
  background: rgba(255, 255, 255, 0.03);
  backdrop-filter: blur(20px);
  border: 1px solid rgba(255, 255, 255, 0.08);
  border-radius: 32px;
  padding: 48px;
  text-align: center;
  box-shadow: 0 25px 50px -12px rgba(0, 0, 0, 0.5);
}

.logo-area {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 16px;
  margin-bottom: 40px;
}

.landing-logo {
  width: 48px;
  height: 48px;
  border-radius: 12px;
}

.brand-text {
  text-align: left;
}

.brand-name {
  display: block;
  font-size: 24px;
  font-weight: 900;
  letter-spacing: -0.02em;
  line-height: 1;
}

.brand-tagline {
  font-size: 10px;
  font-weight: 800;
  letter-spacing: 0.2em;
  color: var(--muted-2);
}

.hero-title {
  font-size: 42px;
  font-weight: 900;
  letter-spacing: -0.04em;
  line-height: 1.1;
  margin-bottom: 16px;
  background: linear-gradient(to bottom, #fff, #9ca3af);
  -webkit-background-clip: text;
  -webkit-text-fill-color: transparent;
}

.hero-desc {
  font-size: 16px;
  color: var(--muted);
  line-height: 1.6;
  margin-bottom: 40px;
}

.login-action {
  margin-bottom: 48px;
}

.login-btn {
  width: 100%;
  height: 56px;
  background: var(--primary);
  color: #000;
  border: none;
  border-radius: 16px;
  font-size: 18px;
  font-weight: 750;
  cursor: pointer;
  transition: all 0.2s cubic-bezier(0.4, 0, 0.2, 1);
  display: flex;
  align-items: center;
  justify-content: center;
  box-shadow: 0 0 20px rgba(34, 199, 130, 0.3);
}

.login-btn:hover {
  transform: translateY(-2px);
  background: var(--primary-hover);
  box-shadow: 0 0 30px rgba(34, 199, 130, 0.5);
}

.login-btn:active {
  transform: translateY(0);
}

.login-btn:disabled {
  opacity: 0.7;
  cursor: not-allowed;
}

.login-error {
  color: var(--danger);
  font-size: 13px;
  margin-top: 12px;
}

.features-mini {
  display: flex;
  justify-content: center;
  gap: 20px;
}

.f-item {
  font-size: 12px;
  font-weight: 600;
  color: var(--muted);
  display: flex;
  align-items: center;
  gap: 6px;
}

.landing-footer {
  position: absolute;
  bottom: 32px;
  font-size: 12px;
  color: var(--muted-2);
}

.loader {
  width: 24px;
  height: 24px;
  border: 3px solid rgba(0, 0, 0, 0.1);
  border-top-color: #000;
  border-radius: 50%;
  animation: spin 1s linear infinite;
}

@keyframes spin {
  to { transform: rotate(360deg); }
}

@media (max-width: 480px) {
  .glass-card {
    padding: 32px 24px;
    border-radius: 24px;
  }
  .hero-title {
    font-size: 32px;
  }
}
</style>
