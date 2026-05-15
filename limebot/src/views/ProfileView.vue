<!-- 个人主页，展示当前账户的真实用户资料、资产概览、最近跟单记录和收藏地址。 -->
<script setup>
import { computed, onMounted, ref } from 'vue'
import ConnectGate from '../components/ConnectGate.vue'

const authToken = ref(localStorage.getItem('folo_token') || '')
const isLoggedIn = computed(() => !!authToken.value)
const isLoading = ref(false)
const error = ref('')

const profile = ref({
  user: {},
  stats: {},
  recentTrades: [],
  savedAddresses: [],
})

function syncAuth() {
  authToken.value = localStorage.getItem('folo_token') || ''
}

window.addEventListener('storage', syncAuth)
window.addEventListener('tg-login', syncAuth)
window.addEventListener('tg-logout', syncAuth)

function authHeaders() {
  return {
    Authorization: `Bearer ${authToken.value}`,
  }
}

function money2(value) {
  const num = Number(value ?? 0)
  return Number.isFinite(num) ? num.toFixed(2) : '0.00'
}

function shortAddress(address) {
  if (!address || address.length < 12) return address || '-'
  return `${address.slice(0, 6)}...${address.slice(-4)}`
}

async function loadProfile() {
  if (!authToken.value) return
  isLoading.value = true
  error.value = ''
  try {
    const response = await fetch('/api/profile/me', {
      headers: authHeaders(),
    })
    const data = await response.json().catch(() => ({}))
    if (!response.ok) {
      throw new Error(data.error || '读取个人主页失败')
    }
    profile.value = {
      user: data.user || {},
      stats: data.stats || {},
      recentTrades: data.recentTrades || [],
      savedAddresses: data.savedAddresses || [],
    }
  } catch (err) {
    error.value = err.message || '读取个人主页失败'
  } finally {
    isLoading.value = false
  }
}

onMounted(loadProfile)
</script>

<template>
  <ConnectGate
    v-if="!isLoggedIn"
    title="连接钱包以继续"
    description="登录后才能看到当前账户的真实个人主页、资产概览和收藏地址。"
    button-label="登录"
  />

  <section v-else class="page-stack">
    <article class="panel page-hero">
      <div class="section-head">
        <div class="profile-line">
          <img :src="profile.user.avatarUrl || '/tg_avatar_placeholder.png'" class="profile-line__avatar" alt="avatar" />
          <div>
            <strong>{{ profile.user.displayName || profile.user.email || 'User' }}</strong>
            <span>
              {{ profile.user.telegramUsername || profile.user.email || '已登录账户' }}
            </span>
          </div>
        </div>
        <button class="btn-secondary" type="button" @click="loadProfile">
          {{ isLoading ? '刷新中...' : '刷新资料' }}
        </button>
      </div>
    </article>

    <article v-if="error" class="panel empty-state">
      {{ error }}
    </article>

    <template v-else>
      <section class="dashboard-metrics">
        <article class="metric-card">
          <span>总资产</span>
          <strong>${{ money2(profile.stats.portfolioValue) }}</strong>
          <small>现金 + 持仓</small>
        </article>
        <article class="metric-card">
          <span>现金余额</span>
          <strong>${{ money2(profile.stats.cashBalance) }}</strong>
          <small>Polymarket pUSD</small>
        </article>
        <article class="metric-card">
          <span>持仓价值</span>
          <strong>${{ money2(profile.stats.positionValue) }}</strong>
          <small>当前账户持仓</small>
        </article>
        <article class="metric-card">
          <span>收藏地址</span>
          <strong>{{ profile.stats.savedAddressCount || 0 }}</strong>
          <small>已保存聪明钱地址</small>
        </article>
      </section>

      <div class="profile-grid">
        <article class="panel">
          <div class="section-head">
            <div>
              <h2 class="section-title section-title--small">账户信息</h2>
              <p class="section-copy">这里展示当前登录用户的真实账户资料。</p>
            </div>
          </div>
          <div class="tag-row">
            <span class="soft-chip">邀请码 {{ profile.user.referralCode || '-' }}</span>
            <span class="soft-chip">创建时间 {{ profile.user.createdAt || '-' }}</span>
            <span class="soft-chip">最近登录 {{ profile.user.lastLoginAt || '-' }}</span>
            <span class="soft-chip">
              当前跟单 {{ profile.stats.runningFollow ? `运行中 · ${shortAddress(profile.stats.runningTarget)}` : '未启动' }}
            </span>
          </div>
        </article>

        <article class="panel">
          <div class="section-head">
            <div>
              <h2 class="section-title section-title--small">收藏地址</h2>
              <p class="section-copy">你收藏过的地址会在这里同步显示。</p>
            </div>
          </div>
          <div v-if="profile.savedAddresses.length" class="saved-mini-list">
            <div v-for="item in profile.savedAddresses.slice(0, 6)" :key="item.id" class="saved-mini-row">
              <strong>{{ item.label }}</strong>
              <span>{{ shortAddress(item.address) }}</span>
            </div>
          </div>
          <div v-else class="empty-state empty-state--inline">还没有收藏地址</div>
        </article>
      </div>

      <article class="panel">
        <div class="section-head">
          <div>
            <h2 class="section-title section-title--small">最近跟单记录</h2>
            <p class="section-copy">这里直接读取后端落库的真实跟单流水。</p>
          </div>
        </div>

        <div v-if="profile.recentTrades.length" class="address-table">
          <article v-for="item in profile.recentTrades" :key="item.id" class="address-card">
            <div class="address-card__head">
              <div>
                <strong>{{ item.side || '-' }} {{ item.followSize || '-' }} @ {{ item.followPrice || '-' }}</strong>
                <span>目标 {{ shortAddress(item.targetUser) }} · {{ item.localTime || item.createdAt || '-' }}</span>
              </div>
              <span class="status-pill" :class="item.status === 'success' ? 'status-pill--live' : ''">{{ item.status }}</span>
            </div>
            <div class="tag-row">
              <span class="soft-chip">交易额 ${{ money2(item.tradeValueUsdc) }}</span>
              <span class="soft-chip">手续费 ${{ money2(item.feeUsdc) }}</span>
              <span v-if="item.reason" class="soft-chip">{{ item.reason }}</span>
              <span v-if="item.errorMsg" class="soft-chip">{{ item.errorMsg }}</span>
            </div>
          </article>
        </div>
        <div v-else class="empty-state empty-state--inline">暂无跟单记录</div>
      </article>
    </template>
  </section>
</template>

<style scoped>
.profile-grid {
  display: grid;
  grid-template-columns: 1.2fr 1fr;
  gap: 18px;
}

.saved-mini-list {
  display: grid;
  gap: 10px;
}

.saved-mini-row {
  display: flex;
  justify-content: space-between;
  gap: 16px;
  padding: 12px 0;
  border-bottom: 1px solid rgba(255, 255, 255, 0.06);
}

.saved-mini-row span {
  color: var(--muted);
  font-size: 13px;
}

.empty-state--inline {
  padding: 32px 0;
}

@media (max-width: 980px) {
  .profile-grid {
    grid-template-columns: 1fr;
  }
}
</style>
