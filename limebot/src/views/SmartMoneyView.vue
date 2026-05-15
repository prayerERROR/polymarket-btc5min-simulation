<!-- 聪明钱页面，展示 Polymarket 官方排行榜并提供一键跳转跟单入口。 -->
<script setup>
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'

const route = useRoute()
const router = useRouter()

const API_BASE = '/api/smart-money/leaderboard'
const POLYMARKET_API_BASE = 'https://data-api.polymarket.com/v1/leaderboard'
const CACHE_TTL_MS = 5 * 60 * 1000

const periods = [
  { key: 'DAY', label: '今日' },
  { key: 'WEEK', label: '本周' },
  { key: 'MONTH', label: '本月' },
  { key: 'ALL', label: '总榜' },
]

const categories = [
  { key: 'OVERALL', label: '全部分类' },
  { key: 'POLITICS', label: '政治' },
  { key: 'SPORTS', label: '体育' },
  { key: 'CRYPTO', label: '加密货币' },
  { key: 'FINANCE', label: '金融' },
  { key: 'CULTURE', label: '文化' },
  { key: 'WEATHER', label: '天气' },
]

const sortOptions = [
  { key: 'PNL', label: '利润' },
  { key: 'VOLUME', label: '成交量' },
]

const period = ref('DAY')
const category = ref('OVERALL')
const sortBy = ref('PNL')
const limit = ref(50)
const rows = ref([])
const loading = ref(false)
const error = ref('')

const buyEnabled = ref(true)
const maxAmount = ref('100')
const searchKeyword = ref('')
const toast = ref('')
let requestId = 0

const filteredRows = computed(() => {
  const keyword = searchKeyword.value.trim().toLowerCase()
  if (!keyword) return rows.value
  return rows.value.filter((row) =>
    [row.userName, row.proxyWallet, row.profileName].some((value) =>
      String(value || '')
        .toLowerCase()
        .includes(keyword),
    ),
  )
})

function isLoggedIn() {
  return !!localStorage.getItem('folo_token')
}

async function fetchLeaderboard() {
  const currentRequest = requestId + 1
  requestId = currentRequest
  const cacheKey = leaderboardCacheKey()
  const cached = readLeaderboardCache(cacheKey)
  if (cached) {
    rows.value = cached
  }
  loading.value = !cached.length
  error.value = ''
  try {
    const data = await fetchLeaderboardJson()
    if (currentRequest !== requestId) return
    rows.value = Array.isArray(data) ? data : []
    writeLeaderboardCache(cacheKey, rows.value)
  } catch (err) {
    if (currentRequest !== requestId) return
    if (!cached.length) {
      rows.value = []
    }
    error.value = err.message || '加载失败'
  } finally {
    if (currentRequest === requestId) {
      loading.value = false
    }
  }
}

async function fetchLeaderboardJson() {
  const query = `category=${category.value}&timePeriod=${period.value}&orderBy=${sortBy.value}&limit=${limit.value}`
  const res = await fetch(`${API_BASE}?${query}`)
  if (res.ok) {
    return res.json()
  }
  if (res.status !== 404) {
    throw new Error(`HTTP ${res.status}`)
  }

  const fallback = await fetch(`${POLYMARKET_API_BASE}?${query}`)
  if (!fallback.ok) {
    throw new Error(`HTTP ${fallback.status}`)
  }
  return fallback.json()
}

function leaderboardCacheKey() {
  return `smart-money:${category.value}:${period.value}:${sortBy.value}:${limit.value}`
}

function readLeaderboardCache(key) {
  try {
    const cached = JSON.parse(localStorage.getItem(key) || 'null')
    if (!cached || Date.now() - cached.savedAt > CACHE_TTL_MS || !Array.isArray(cached.rows)) {
      return []
    }
    return cached.rows
  } catch {
    return []
  }
}

function writeLeaderboardCache(key, value) {
  try {
    localStorage.setItem(key, JSON.stringify({ savedAt: Date.now(), rows: value }))
  } catch {
    // Storage can be full or disabled; the live request still works.
  }
}

function displayName(row) {
  if (row.userName && !row.userName.startsWith('0x')) return row.userName
  const wallet = row.proxyWallet || ''
  return wallet.length > 12 ? `${wallet.slice(0, 6)}...${wallet.slice(-4)}` : wallet
}

function seededAvatar(seed) {
  const text = String(seed || 'smart-money')
  let hash = 0
  for (let index = 0; index < text.length; index += 1) {
    hash = (hash * 31 + text.charCodeAt(index)) >>> 0
  }
  return `/p${(hash % 15) + 1}.png`
}

function traderAvatar(row) {
  return row.profileImage || seededAvatar(row.proxyWallet || row.userName || row.profileName)
}

function polymarketProfileUrl(row) {
  return `https://polymarket.com/profile/${encodeURIComponent(row.proxyWallet || '')}`
}

function formatUsd(value) {
  if (value == null) return '-'
  const abs = Math.abs(value)
  if (abs >= 1_000_000) return `${value >= 0 ? '+' : ''}$${(value / 1_000_000).toFixed(1)}M`
  if (abs >= 1_000) return `${value >= 0 ? '+' : ''}$${(value / 1_000).toFixed(1)}K`
  return `${value >= 0 ? '+' : ''}$${Number(value).toFixed(0)}`
}

function profitClass(value) {
  if (value > 0) return 'smart-money__value--positive'
  if (value < 0) return 'smart-money__value--negative'
  return ''
}

function openFollow(row) {
  if (!isLoggedIn()) {
    window.dispatchEvent(
      new CustomEvent('folo-open-auth-modal', {
        detail: {
          title: '连接钱包以继续',
          description: '登录后即可继续跟单这位聪明钱交易员。',
        },
      }),
    )
    return
  }
  router.push(`/config/simple?target=${encodeURIComponent(row.proxyWallet || '')}`)
}

function showToast(message) {
  toast.value = message
  window.setTimeout(() => {
    if (toast.value === message) toast.value = ''
  }, 2600)
}

async function saveAddress(row) {
  if (!isLoggedIn()) {
    window.dispatchEvent(
      new CustomEvent('folo-open-auth-modal', {
        detail: {
          title: '登录后才能收藏地址',
          description: '先连接账户，再把这位聪明钱加入你的收藏列表。',
        },
      }),
    )
    return
  }

  try {
    const response = await fetch('/api/saved-addresses', {
      method: 'POST',
      headers: {
        Authorization: `Bearer ${localStorage.getItem('folo_token') || ''}`,
        'Content-Type': 'application/json',
      },
      body: JSON.stringify({
        address: row.proxyWallet || '',
        label: displayName(row),
        source: 'smart-money',
      }),
    })
    const data = await response.json().catch(() => ({}))
    if (!response.ok) {
      throw new Error(data.error || '收藏地址失败')
    }
    showToast('地址已收藏')
  } catch (err) {
    showToast(err.message || '收藏地址失败')
  }
}

onMounted(() => {
  if (typeof route.query.q === 'string') {
    searchKeyword.value = route.query.q
  }
  fetchLeaderboard()
})
watch([period, category, sortBy], fetchLeaderboard)
</script>

<template>
  <section class="smart-money-page">
    <div class="module-subnav">
      <button type="button" class="module-subnav__item module-subnav__item--active">聪明钱</button>
    </div>

    <div class="smart-money-toolbar">
      <div class="smart-money-toolbar__left">
        <button
          v-for="item in periods"
          :key="item.key"
          type="button"
          class="smart-pill"
          :class="{ 'smart-pill--active': period === item.key }"
          @click="period = item.key"
        >
          {{ item.label }}
        </button>


      </div>

      <div class="smart-money-toolbar__right">
        <label class="smart-inline-toggle">
          <span>⚡ 买入</span>
          <input v-model="buyEnabled" type="checkbox" />
        </label>
        <label class="smart-inline-input">
          <span>$ 最高</span>
          <input v-model="maxAmount" type="text" inputmode="decimal" />
        </label>
        <label class="smart-inline-search">
          <span>⌕</span>
          <input v-model="searchKeyword" type="text" placeholder="在列表中搜索钱包/市场" />
        </label>
      </div>
    </div>

    <div class="smart-money-filters">
      <label>
        <span>类别</span>
        <select v-model="category">
          <option v-for="item in categories" :key="item.key" :value="item.key">{{ item.label }}</option>
        </select>
      </label>
      <label>
        <span>金额</span>
        <div class="smart-range">
          <input :value="maxAmount" type="text" inputmode="decimal" />
          <em>$</em>
          <span>至</span>
          <input type="text" placeholder="最大" inputmode="decimal" />
          <em>$</em>
        </div>
      </label>
      <label>
        <span>价格</span>
        <div class="smart-range">
          <input type="text" placeholder="最小" inputmode="decimal" />
          <em>¢</em>
          <span>至</span>
          <input type="text" placeholder="最大" inputmode="decimal" />
          <em>¢</em>
        </div>
      </label>
    </div>

    <div class="smart-money-table">
      <div class="smart-money-table__head">
        <span>时间</span>
        <span>交易员</span>
        <span>利润</span>
        <span>成交量</span>
        <span>操作</span>
      </div>

      <div v-if="loading" class="smart-money-table__empty">正在加载聪明钱数据...</div>
      <div v-else-if="error" class="smart-money-table__empty">{{ error }}</div>
      <div v-else-if="!filteredRows.length" class="smart-money-table__empty">暂无聪明钱数据</div>

      <div v-for="row in filteredRows" :key="row.proxyWallet" class="smart-money-row">
        <span>{{ row.rank }}</span>
        <a
          class="smart-trader"
          :href="polymarketProfileUrl(row)"
          target="_blank"
          rel="noreferrer"
          :title="`打开 Polymarket 主页：${row.proxyWallet || displayName(row)}`"
        >
          <img :src="traderAvatar(row)" class="smart-trader__avatar" alt="" loading="lazy" decoding="async" />
          <div class="smart-trader__meta">
            <strong>{{ displayName(row) }}</strong>
            <small>{{ row.proxyWallet?.slice(0, 6) }}...{{ row.proxyWallet?.slice(-4) }}</small>
          </div>
        </a>
        <strong class="smart-money__value" :class="profitClass(row.pnl)">{{ formatUsd(row.pnl) }}</strong>
        <span>{{ formatUsd(row.vol).replace('+', '') }}</span>
        <div class="smart-money-actions">
          <button type="button" class="smart-follow-btn smart-follow-btn--ghost" @click="saveAddress(row)">收藏</button>
          <button type="button" class="smart-follow-btn" @click="openFollow(row)">跟单</button>
        </div>
      </div>
    </div>

    <transition name="toast-fade">
      <div v-if="toast" class="settings-toast">{{ toast }}</div>
    </transition>
  </section>
</template>

<style scoped>
.smart-money-page {
  min-height: calc(100vh - 58px);
  background: var(--bg);
}



.smart-money-toolbar,
.smart-money-filters,
.smart-money-table__head,
.smart-money-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: 16px;
  padding: 12px 16px;
  border-bottom: 1px solid var(--border);
}

.smart-money-toolbar__left,
.smart-money-toolbar__right {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
}

.smart-pill,
.smart-money-filters select,
.smart-range input,
.smart-inline-input input,
.smart-inline-search input {
  height: 34px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--input-bg);
  color: var(--text);
}

.smart-pill {
  padding: 0 12px;
  cursor: pointer;
}

.smart-pill--active {
  background: var(--panel);
  color: var(--text);
}

.smart-inline-toggle {
  display: flex;
  align-items: center;
  gap: 8px;
  color: var(--muted);
  font-size: 13px;
}

.smart-inline-input,
.smart-inline-search,
.smart-money-filters label {
  display: flex;
  align-items: center;
  gap: 8px;
  color: var(--muted);
  font-size: 12px;
}

.smart-inline-input input {
  width: 92px;
  padding: 0 12px;
}

.smart-inline-search input {
  width: 220px;
  padding: 0 12px;
}

.smart-money-filters {
  grid-template-columns: repeat(3, minmax(0, 1fr));
  align-items: end;
}

.smart-money-filters label {
  display: grid;
  gap: 8px;
}

.smart-money-filters select {
  padding: 0 12px;
}

.smart-range {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto auto minmax(0, 1fr) auto;
  gap: 8px;
  align-items: center;
}

.smart-range input {
  width: 100%;
  padding: 0 12px;
}

.smart-money-table__head,
.smart-money-row {
  grid-template-columns: 80px minmax(280px, 1.5fr) minmax(140px, 0.8fr) minmax(140px, 0.8fr) 100px;
}

.smart-money-table__head {
  color: var(--muted);
  font-size: 12px;
}

.smart-money-row {
  min-height: 64px;
  color: var(--text);
}

.smart-trader {
  display: flex;
  align-items: center;
  gap: 12px;
  color: inherit;
  text-decoration: none;
}

.smart-trader:hover .smart-trader__meta strong {
  color: var(--primary);
}

.smart-trader__avatar {
  width: 28px;
  height: 28px;
  border-radius: 999px;
  object-fit: cover;
  background: var(--panel);
}

.smart-trader__avatar--fallback {
  display: grid;
  place-items: center;
}

.smart-trader__meta {
  display: grid;
  gap: 2px;
}

.smart-trader__meta strong {
  font-size: 13px;
}

.smart-trader__meta small {
  color: var(--muted);
  font-size: 12px;
}

.smart-money__value--positive {
  color: #22c55e;
}

.smart-money__value--negative {
  color: #f87171;
}

.smart-follow-btn {
  min-width: 72px;
  height: 32px;
  border: 1px solid rgba(34, 197, 94, 0.25);
  border-radius: 8px;
  background: rgba(34, 197, 94, 0.08);
  color: #6ee7b7;
  cursor: pointer;
}

.smart-follow-btn--ghost {
  border-color: rgba(255, 255, 255, 0.08);
  background: rgba(255, 255, 255, 0.03);
  color: #d1d5db;
}

.smart-money-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}

.smart-money-table__empty {
  min-height: 420px;
  display: grid;
  place-items: center;
  color: #8d8d8d;
}

@media (max-width: 960px) {
  .smart-money-toolbar,
  .smart-money-filters {
    grid-template-columns: 1fr;
  }

  .smart-money-table {
    overflow-x: auto;
  }

  .smart-money-table__head,
  .smart-money-row {
    min-width: 860px;
  }
}
</style>
