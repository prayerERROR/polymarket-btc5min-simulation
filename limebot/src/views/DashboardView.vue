<!-- 首页工作台，展示真实持仓、跟单历史和统计概览。 -->
<script setup>
import { computed, onMounted, ref } from 'vue'
import { t } from '../utils/i18n'

const activeTab = ref('positions')
const positions = ref([])
const trades = ref([])
const historyPnl = ref(null)
const isLoading = ref(false)
const error = ref('')
const search = ref('')

async function readJson(response, fallbackMessage) {
  const data = await response.json().catch(() => ({}))
  if (!response.ok) {
    throw new Error(data.error || fallbackMessage)
  }
  return data
}

async function loadHomeData() {
  isLoading.value = true
  error.value = ''
  try {
    const [dashboardResponse, tradeResponse] = await Promise.all([
      fetch('/api/dashboard'),
      fetch('/api/follow/trades'),
    ])
    const [dashboardData, tradeData] = await Promise.all([
      readJson(dashboardResponse, '读取持仓数据失败'),
      readJson(tradeResponse, '读取历史失败'),
    ])
    positions.value = dashboardData.positions || []
    historyPnl.value = dashboardData.historyPnl || null
    trades.value = tradeData.trades || []
  } catch (err) {
    error.value = err.message || '读取首页数据失败'
  } finally {
    isLoading.value = false
  }
}

const filteredPositions = computed(() => {
  const keyword = search.value.trim().toLowerCase()
  if (!keyword) return positions.value
  return positions.value.filter((item) =>
    [item.market, item.outcome, item.conditionId].some((value) => String(value || '').toLowerCase().includes(keyword)),
  )
})

const filteredTrades = computed(() => {
  const keyword = search.value.trim().toLowerCase()
  if (!keyword) return trades.value
  return trades.value.filter((item) =>
    [item.targetUser, item.tokenId, item.side, item.status, item.reason, item.errorMsg].some((value) =>
      String(value || '').toLowerCase().includes(keyword),
    ),
  )
})

const totalPositionValue = computed(() =>
  positions.value.reduce((sum, item) => sum + Number(item.value || 0), 0).toFixed(2),
)

const successTrades = computed(() => trades.value.filter((item) => item.status === 'success').length)
const failedTrades = computed(() => trades.value.filter((item) => item.status === 'failed').length)
const skippedTrades = computed(() => trades.value.filter((item) => item.status === 'skipped').length)
const successRate = computed(() => {
  if (!trades.value.length) return '0.00%'
  return `${((successTrades.value / trades.value.length) * 100).toFixed(2)}%`
})
const totalVolume = computed(() =>
  trades.value
    .reduce((sum, item) => sum + Number(item.tradeValueUsdc || 0), 0)
    .toFixed(2),
)

const formattedTotalPnl = computed(() => {
  const pnl = historyPnl.value?.totalPnl || '0.00'
  const val = parseFloat(pnl.replace(/[^\d.-]/g, '')) || 0
  return (val >= 0 ? '+' : '') + '$' + Math.abs(val).toFixed(2)
})

const latestTrades = computed(() => filteredTrades.value.slice(0, 5))
const latestTarget = computed(() => trades.value.find((item) => item.targetUser)?.targetUser || '0x466f...2f6f')

function maskAddress(address) {
  if (!address || address.length < 12) return address || '-'
  return `${address.slice(0, 6)}...${address.slice(-4)}`
}

function tradeStatusText(status) {
  if (status === 'success') return '成功'
  if (status === 'failed') return '失败'
  if (status === 'skipped') return '跳过'
  return status || '-'
}

function tradeStatusClass(status) {
  if (status === 'success') return 'status-pill--live'
  if (status === 'skipped') return 'status-pill--warn'
  if (status === 'failed') return 'status-pill--error'
  return ''
}

function resultStatusClass(resultText) {
  if (!resultText) return ''
  if (resultText.includes('赢') || resultText.includes('+')) return 'text-green'
  if (resultText.includes('输') || resultText.includes('-')) return 'text-danger'
  return 'text-muted'
}

onMounted(loadHomeData)
</script>

<template>
  <section class="home-workspace">

    <section class="dashboard-metrics">
      <article class="dashboard-card">
        <div>
          <p>{{ t({ zh: '总资产', en: 'Total Assets' }) }}</p>
          <strong>${{ totalPositionValue }}</strong>
        </div>
      </article>
      <article class="dashboard-card">
        <div>
          <p>{{ t({ zh: '当前持仓', en: 'Open Positions' }) }}</p>
          <strong>{{ positions.length }}</strong>
        </div>
      </article>
      <article class="dashboard-card">
        <div>
          <p>{{ t({ zh: '跟单记录', en: 'Follow Records' }) }}</p>
          <strong>{{ trades.length }}</strong>
        </div>
      </article>
      <article class="dashboard-card">
        <div>
          <p>{{ t({ zh: '成功率', en: 'Success Rate' }) }}</p>
          <strong>{{ successRate }}</strong>
        </div>
      </article>
      <article class="dashboard-card">
        <div>
          <p>跟单盈亏</p>
          <strong :class="formattedTotalPnl.startsWith('-') ? 'text-danger' : 'text-green'">{{ formattedTotalPnl }}</strong>
        </div>
      </article>
      <article class="dashboard-card">
        <div>
          <p>交易量</p>
          <strong>${{ totalVolume }}</strong>
        </div>
      </article>
    </section>



    <header class="portfolio-toolbar">
      <div class="portfolio-tabs">
        <button type="button" :class="{ 'portfolio-tab--active': activeTab === 'positions' }" @click="activeTab = 'positions'">
          持仓
        </button>
        <button type="button" :class="{ 'portfolio-tab--active': activeTab === 'history' }" @click="activeTab = 'history'">
          历史
        </button>
      </div>

      <div class="portfolio-tools">
        <label class="portfolio-search">
          <span>⌕</span>
          <input v-model="search" type="text" placeholder="搜索..." />
        </label>
      </div>
    </header>

    <article class="portfolio-table panel">
      <div v-if="activeTab === 'positions'" class="portfolio-head portfolio-head--positions">
        <span>持仓市场</span>
        <span>价格趋势</span>
        <span>持仓总额</span>
        <span>持有份额</span>
        <span>累计盈亏</span>
        <span style="text-align: right;">操作</span>
      </div>

      <div v-if="activeTab === 'history'" class="portfolio-head portfolio-head--history">
        <span>时间</span>
        <span>目标钱包</span>
        <span>方向</span>
        <span>价格 / 数量</span>
        <span>状态</span>
        <span>结果</span>
      </div>

      <div v-if="activeTab === 'positions'" class="portfolio-body">
        <article v-for="item in filteredPositions" :key="`${item.conditionId}-${item.outcome}`" class="portfolio-row portfolio-row--positions">
          <div class="pos-market-cell">
            <div class="pos-icon-box">
              <img :src="item.icon || '/icon.png'" class="pos-icon" alt="market icon" />
            </div>
            <div class="pos-market-info">
              <strong class="pos-title">{{ item.market }}</strong>
              <div class="pos-meta">
                <span class="outcome-badge" :class="item.outcome.toLowerCase() === 'yes' ? 'badge-yes' : 'badge-no'">
                  {{ item.outcome }} {{ item.currentPrice }}¢
                </span>
                <span class="shares-text">{{ item.size }} shares</span>
              </div>
            </div>
          </div>

          <div class="pos-price-cell">
            <span class="price-label">{{ item.avgPrice || item.currentPrice }}¢</span>
            <span class="price-arrow">→</span>
            <span class="price-current">{{ item.currentPrice }}¢</span>
          </div>

          <div class="pos-value-cell">
            <strong>$ {{ item.value }}</strong>
          </div>

          <div class="pos-shares-cell">
            <span>{{ item.size }}</span>
          </div>

          <div class="pos-pnl-cell" :class="Number(item.percentPnl) >= 0 ? 'text-green' : 'text-danger'">
            <strong>{{ Number(item.percentPnl) >= 0 ? '+' : '' }}${{ item.cashPnl || '0.00' }}</strong>
            <small>({{ item.percentPnl }}%)</small>
          </div>

          <div class="pos-actions-cell">
            <button class="pos-sell-btn">Sell</button>
            <button class="pos-share-btn">
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><path d="M4 12v8a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-8"></path><polyline points="16 6 12 2 8 6"></polyline><line x1="12" y1="2" x2="12" y2="15"></line></svg>
            </button>
          </div>
        </article>

        <div v-if="!filteredPositions.length" class="portfolio-empty">
          <span class="portfolio-empty__mark"></span>
          <p>{{ error || (isLoading ? '正在加载...' : '暂无数据。') }}</p>
        </div>
      </div>

      <div v-else class="portfolio-body">
        <article v-for="item in filteredTrades" :key="item.id" class="portfolio-row portfolio-row--history">
          <span>{{ item.localTime || item.createdAt || '-' }}</span>
          <span>{{ item.targetUser }}</span>
          <span>{{ item.side || '-' }}</span>
          <span>{{ item.followPrice || '-' }} / {{ item.followSize || '-' }}</span>
          <span class="status-pill" :class="tradeStatusClass(item.status)">
            {{ tradeStatusText(item.status) }}
          </span>
          <span :class="resultStatusClass(historyPnl?.tokenResults?.[item.tokenId])">
            <strong v-if="historyPnl?.tokenResults?.[item.tokenId]">{{ historyPnl?.tokenResults?.[item.tokenId] }}</strong>
            <span v-else>-</span>
          </span>
        </article>

        <div v-if="!filteredTrades.length" class="portfolio-empty">
          <span class="portfolio-empty__mark"></span>
          <p>{{ error || (isLoading ? '正在加载...' : '暂无数据。') }}</p>
        </div>
      </div>
    </article>

  </section>
</template>
