<!-- 邀请返佣页，展示邀请码、邀请关系、返佣明细和提现申请。 -->
<script setup>
import { computed, onMounted, onUnmounted, ref, reactive } from 'vue'
import { useRoute } from 'vue-router'

const route = useRoute()
const isLoading = ref(false)
const activeTab = ref('invitees')
const toast = ref('')
const token = ref(localStorage.getItem('folo_token') || '')
const isLoggedIn = computed(() => !!token.value)

const summary = reactive({
  referralCode: '', inviteLink: '',
  availableCommission: '0', totalCommission: '0',
  withdrawnCommission: '0', pendingWithdrawal: '0',
  inviteeCount: 0, level1Count: 0, level2Count: 0, level3Count: 0,
})

const invitees = ref([])
const commissions = ref([])
const commissionsTotal = ref(0)
const withdrawals = ref([])
const bindCode = ref('')
const withdrawForm = reactive({ amountUsdc: '', payoutAddress: '', chain: 'polygon' })

let toastTimer, pollTimer

function showToast(msg) {
  toast.value = msg
  if (toastTimer) clearTimeout(toastTimer)
  toastTimer = setTimeout(() => { toast.value = '' }, 3000)
}

function authHeaders() {
  return { 'Authorization': `Bearer ${token.value}`, 'Content-Type': 'application/json' }
}

function money2(value) {
  const n = Number(value ?? 0)
  return Number.isFinite(n) ? n.toFixed(2) : '0.00'
}

async function api(res) {
  const data = await res.json().catch(() => ({}))
  if (!res.ok) throw new Error(data.error || '请求失败')
  return data
}

// Listen for sidebar login
function onTgLogin() { 
  token.value = localStorage.getItem('folo_token') || ''; 
  if (token.value) loadAll() 
}
function onTgLogout() { token.value = ''; resetSummary() }

function resetSummary() {
  Object.assign(summary, {
    referralCode: '', inviteLink: '',
    availableCommission: '0', totalCommission: '0',
    withdrawnCommission: '0', pendingWithdrawal: '0',
    inviteeCount: 0, level1Count: 0, level2Count: 0, level3Count: 0,
  })
  invitees.value = []
  commissions.value = []
  withdrawals.value = []
}

async function loadAll() {
  if (!token.value) return
  isLoading.value = true
  try {
    const [sumResult, invResult, comResult, witResult] = await Promise.allSettled([
      fetch('/api/referral/summary', { headers: authHeaders() }).then(r => api(r)),
      fetch('/api/referral/invitees', { headers: authHeaders() }).then(r => api(r)),
      fetch('/api/referral/commissions?pageSize=50', { headers: authHeaders() }).then(r => api(r)),
      fetch('/api/referral/withdrawals', { headers: authHeaders() }).then(r => api(r)),
    ])

    if (sumResult.status === 'fulfilled') {
      Object.assign(summary, sumResult.value)
    } else {
      throw sumResult.reason
    }

    if (invResult.status === 'fulfilled') {
      invitees.value = invResult.value.items || []
    } else {
      console.error('Failed to load referral invitees:', invResult.reason)
      invitees.value = []
      showToast(invResult.reason?.message || '邀请列表加载失败')
    }

    if (comResult.status === 'fulfilled') {
      commissions.value = comResult.value.items || []
      commissionsTotal.value = comResult.value.total || 0
    } else {
      console.error('Failed to load referral commissions:', comResult.reason)
      commissions.value = []
    }

    if (witResult.status === 'fulfilled') {
      withdrawals.value = witResult.value.items || []
    } else {
      console.error('Failed to load referral withdrawals:', witResult.reason)
      withdrawals.value = []
    }
  } catch (err) {
    console.error('Failed to load referral data:', err)
    showToast(err.message || '返佣数据加载失败')
  } finally {
    isLoading.value = false
  }
}

async function doBind() {
  try {
    await api(await fetch('/api/referral/bind', { method: 'POST', headers: authHeaders(), body: JSON.stringify({ referralCode: bindCode.value }) }))
    showToast('绑定成功'); bindCode.value = ''; await loadAll()
  } catch (e) { showToast(e.message) }
}

async function doWithdraw() {
  if (!withdrawForm.amountUsdc || !withdrawForm.payoutAddress) {
    showToast('请填写完整提现信息')
    return
  }
  try {
    await api(await fetch('/api/referral/withdrawals', { method: 'POST', headers: authHeaders(), body: JSON.stringify(withdrawForm) }))
    showToast('提现申请已提交'); withdrawForm.amountUsdc = ''; withdrawForm.payoutAddress = ''; await loadAll()
  } catch (e) { showToast(e.message) }
}

function copyLink() { 
  if (!summary.inviteLink) return
  navigator.clipboard.writeText(summary.inviteLink).then(() => showToast('链接已复制')) 
}

function shareX() {
  if (!summary.inviteLink) return
  const text = encodeURIComponent('我正在用 Folo 跟单 Polymarket，邀请你一起使用：')
  window.open(`https://twitter.com/intent/tweet?text=${text}&url=${encodeURIComponent(summary.inviteLink)}`, '_blank')
}

function shareTelegram() {
  if (!summary.inviteLink) return
  window.open(`https://t.me/share/url?url=${encodeURIComponent(summary.inviteLink)}&text=${encodeURIComponent('加入 Folo 跟单 Polymarket')}`, '_blank')
}

onMounted(() => { 
  const refCode = Array.isArray(route.query.ref) ? route.query.ref[0] : route.query.ref
  if (typeof refCode === 'string' && refCode.trim()) {
    localStorage.setItem('folo_ref_code', refCode.trim())
    bindCode.value = refCode.trim()
  }
  token.value = localStorage.getItem('folo_token') || ''
  if (token.value) loadAll()
  window.addEventListener('tg-login', onTgLogin)
  window.addEventListener('tg-logout', onTgLogout) 
})
onUnmounted(() => { 
  window.removeEventListener('tg-login', onTgLogin)
  window.removeEventListener('tg-logout', onTgLogout)
  if (pollTimer) clearInterval(pollTimer) 
})
</script>

<template>
  <section class="referral-page">
    <div class="module-subnav">
      <div class="module-subnav__item module-subnav__item--active">邀请返佣</div>
    </div>

    <!-- Authenticated Content -->
    <div v-if="isLoggedIn">
      <article class="referral-rule-banner">
        <div>
          <span>奖励规则说明</span>
          <strong>平台每笔跟单交易收取 1% 手续费，并按三级邀请关系自动结算返佣。</strong>
          <p>订单会带上 Folo 的 Builder Code，Polymarket 按 Builder Fees 结算 1% 手续费；系统再按邀请层级记录返佣。</p>
        </div>
        <div class="referral-coin-card">$</div>
      </article>

      <article class="referral-link-card">
        <h2>邀请链接</h2>
        <div class="referral-link-row">
          <div class="referral-link-url"><label>邀请链接</label><code>{{ summary.inviteLink || '正在加载邀请链接...' }}</code></div>
          <button class="task-btn" @click="copyLink" :disabled="!summary.inviteLink">复制链接</button>
          <button class="task-btn" @click="shareX" :disabled="!summary.inviteLink">分享 X</button>
          <button class="task-btn" @click="shareTelegram" :disabled="!summary.inviteLink">分享 TG</button>
        </div>
      </article>

      <section class="referral-overview-card">
        <div class="referral-overview-stat">
          <span>可提现</span>
          <strong>$ {{ money2(summary.availableCommission) }}</strong>
          <button class="task-btn task-btn--primary" @click="activeTab = 'withdrawals'">提现</button>
        </div>
        <div class="referral-overview-stat"><span>已提现</span><strong>$ {{ money2(summary.withdrawnCommission) }}</strong></div>
        <div class="referral-overview-stat"><span>累计返佣</span><strong>$ {{ money2(summary.totalCommission) }}</strong></div>
        <div class="referral-overview-stat"><span>累计邀请</span><strong>{{ summary.inviteeCount }}</strong></div>
      </section>

      <div class="referral-main-grid">
        <article class="referral-panel">
          <div class="referral-panel-head"><h2>我的返佣</h2><span>按平台 1% 手续费计算</span></div>
          <div class="referral-rate-table">
            <div><span>#1 / 25%</span><strong>{{ summary.level1Count }}</strong><em>$ {{ money2(summary.totalCommission) }}</em></div>
            <div><span>#2 / 3%</span><strong>{{ summary.level2Count }}</strong><em>自动统计</em></div>
            <div><span>#3 / 2%</span><strong>{{ summary.level3Count }}</strong><em>自动统计</em></div>
          </div>
        </article>

        <article class="referral-panel">
          <div class="referral-panel-head"><h2>邀请列表</h2><span>直接邀请用户</span></div>
          <div class="referral-mini-head referral-grid--invitees"><span>账号</span><span>层级</span><span>注册时间</span><span>交易额</span><span>返佣</span></div>
          <div v-for="item in invitees.slice(0, 5)" :key="item.userId" class="referral-mini-row referral-grid--invitees">
            <span>{{ item.username }}</span><span>L{{ item.level }}</span><span>{{ item.joinedAt || '-' }}</span><span>$ {{ money2(item.totalTradeValue) }}</span><span>$ {{ money2(item.totalCommissionGenerated) }}</span>
          </div>
          <div v-if="!invitees.length" class="referral-empty referral-empty--compact">暂无邀请记录</div>
        </article>
      </div>

      <div class="referral-action-row">
        <div class="referral-action-card">
          <h3>绑定邀请码</h3>
          <div class="referral-inline-form">
            <input v-model="bindCode" placeholder="输入邀请码" />
            <button class="task-btn task-btn--primary" @click="doBind">绑定</button>
          </div>
        </div>
        <div class="referral-action-card">
          <h3>申请提现</h3>
          <div class="referral-inline-form referral-inline-form--wide">
            <input v-model="withdrawForm.amountUsdc" placeholder="金额 (USDC)" />
            <input v-model="withdrawForm.payoutAddress" placeholder="提现地址 0x..." />
            <button class="task-btn task-btn--primary" @click="doWithdraw">提现</button>
          </div>
        </div>
      </div>

      <div class="referral-tabs">
        <button :class="{ active: activeTab === 'invitees' }" @click="activeTab = 'invitees'">邀请列表</button>
        <button :class="{ active: activeTab === 'commissions' }" @click="activeTab = 'commissions'">返佣明细</button>
        <button :class="{ active: activeTab === 'withdrawals' }" @click="activeTab = 'withdrawals'">提现记录</button>
      </div>

      <div v-if="activeTab === 'invitees'" class="referral-table-wrap">
        <div class="referral-table-head referral-grid--invitees"><span>用户</span><span>层级</span><span>注册时间</span><span>交易额</span><span>产生返佣</span></div>
        <div v-for="item in invitees" :key="item.userId" class="referral-table-row referral-grid--invitees">
          <span>{{ item.username }}</span><span>L{{ item.level }}</span><span>{{ item.joinedAt }}</span><span>$ {{ money2(item.totalTradeValue) }}</span><span>$ {{ money2(item.totalCommissionGenerated) }}</span>
        </div>
        <div v-if="!invitees.length" class="referral-empty">暂无邀请记录</div>
      </div>

      <div v-if="activeTab === 'commissions'" class="referral-table-wrap">
        <div class="referral-table-head referral-grid--commissions"><span>时间</span><span>层级</span><span>下级</span><span>交易额</span><span>手续费</span><span>比例</span><span>返佣</span><span>状态</span></div>
        <div v-for="item in commissions" :key="item.id" class="referral-table-row referral-grid--commissions">
          <span>{{ item.createdAt }}</span><span>L{{ item.level }}</span><span>{{ item.referredUser }}</span><span>$ {{ money2(item.tradeValueUsdc) }}</span><span>$ {{ money2(item.platformFeeUsdc) }}</span>
          <span>{{ (item.commissionRate * 100).toFixed(0) }}%</span><span class="text-green">$ {{ money2(item.commissionUsdc) }}</span><span>{{ item.status }}</span>
        </div>
        <div v-if="!commissions.length" class="referral-empty">暂无返佣记录</div>
      </div>

      <div v-if="activeTab === 'withdrawals'" class="referral-table-wrap">
        <div class="referral-table-head referral-grid--withdrawals"><span>时间</span><span>金额</span><span>链</span><span>地址</span><span>txHash</span><span>状态</span></div>
        <div v-for="item in withdrawals" :key="item.id" class="referral-table-row referral-grid--withdrawals">
          <span>{{ item.createdAt }}</span><span>$ {{ money2(item.amountUsdc) }}</span><span>{{ item.chain }}</span>
          <span class="referral-addr">{{ item.payoutAddress }}</span><span class="referral-addr">{{ item.txHash || '-' }}</span><span>{{ item.status }}</span>
        </div>
        <div v-if="!withdrawals.length" class="referral-empty">暂无提现记录</div>
      </div>
    </div>

    <!-- Not Logged In Content -->
    <div v-else class="referral-unauth">
      <div class="unauth-card">
        <div class="unauth-icon">🔒</div>
        <h2>需要登录后查看</h2>
        <p>登录后即可生成您的专属邀请链接，并实时查看好友跟单产生的返佣明细。</p>
        <button class="task-btn task-btn--primary" @click="window.dispatchEvent(new CustomEvent('folo-open-auth-modal'))">
          立即登录
        </button>
      </div>
    </div>

    <transition name="toast-fade"><div v-if="toast" class="settings-toast">{{ toast }}</div></transition>
  </section>
</template>

<style scoped>
.referral-page { padding: 0; max-width: none; }


.referral-unauth {
  padding: 80px 20px;
  display: grid;
  place-items: center;
}

.unauth-card {
  max-width: 420px;
  text-align: center;
  padding: 40px;
  background: var(--panel);
  border: 1px solid var(--border);
  border-radius: 24px;
  box-shadow: 0 20px 40px rgba(0,0,0,0.3);
}

.unauth-icon {
  font-size: 48px;
  margin-bottom: 20px;
}

.unauth-card h2 {
  font-size: 24px;
  margin-bottom: 12px;
  color: #fff;
}

.unauth-card p {
  color: var(--muted);
  line-height: 1.6;
  margin-bottom: 32px;
}

.referral-rule-banner {
  min-height: 128px;
  margin-bottom: 18px;
  padding: 22px 26px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 24px;
  overflow: hidden;
  border: 1px solid rgba(34, 199, 130, 0.18);
  border-radius: 14px;
  background:
    radial-gradient(circle at 88% 42%, rgba(34, 199, 130, 0.2), transparent 28%),
    linear-gradient(135deg, #0b120f, #090b0f);
}

.referral-rule-banner span {
  display: block;
  margin-bottom: 8px;
  color: var(--primary);
  font-size: 12px;
  font-weight: 800;
}

.referral-rule-banner strong {
  display: block;
  margin-bottom: 8px;
  color: var(--text);
  font-size: 18px;
}

.referral-rule-banner p {
  max-width: 760px;
  color: var(--muted);
  font-size: 13px;
  line-height: 1.55;
}

.referral-coin-card {
  width: 88px;
  height: 88px;
  display: grid;
  place-items: center;
  border: 1px solid rgba(34, 199, 130, 0.26);
  border-radius: 20px;
  background: rgba(34, 199, 130, 0.12);
  color: var(--primary);
  font-size: 42px;
  font-weight: 900;
}

.referral-link-card { background: var(--panel); border: 1px solid var(--border); border-radius: 12px; padding: 18px 20px; margin-bottom: 14px; }
.referral-link-card h2 { margin-bottom: 12px; font-size: 18px; }
.referral-link-row { display: flex; align-items: center; gap: 24px; flex-wrap: wrap; }
.referral-link-row label { display: block; font-size: 11px; color: var(--muted); margin-bottom: 4px; text-transform: uppercase; letter-spacing: 0.5px; }
.referral-link-row strong { font-size: 18px; color: var(--primary); }
.referral-link-url { flex: 1; min-width: 200px; }
.referral-link-url code { font-size: 13px; color: var(--text-dim); word-break: break-all; }

.referral-overview-card {
  margin-bottom: 14px;
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--panel);
}

.referral-overview-stat {
  min-height: 104px;
  padding: 18px 20px;
  display: grid;
  gap: 8px;
  border-right: 1px solid var(--border);
}

.referral-overview-stat:last-child { border-right: 0; }
.referral-overview-stat span { color: var(--muted); font-size: 12px; font-weight: 700; }
.referral-overview-stat strong { color: var(--text); font-size: 24px; font-weight: 800; }
.referral-overview-stat:first-child strong { color: var(--primary); }

.referral-main-grid {
  margin-bottom: 14px;
  display: grid;
  grid-template-columns: minmax(0, 0.95fr) minmax(0, 1.05fr);
  gap: 14px;
}

.referral-panel {
  min-height: 280px;
  padding: 18px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--panel);
}

.referral-panel-head {
  margin-bottom: 14px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.referral-panel-head h2 { font-size: 18px; }
.referral-panel-head span { color: var(--muted); font-size: 12px; }

.referral-rate-table {
  display: grid;
  gap: 8px;
}

.referral-rate-table div {
  min-height: 48px;
  padding: 0 12px;
  display: grid;
  grid-template-columns: 1fr 90px 120px;
  align-items: center;
  gap: 12px;
  border: 1px solid var(--border);
  border-radius: 9px;
  background: var(--panel-2);
}

.referral-rate-table span { color: var(--text); font-size: 13px; font-weight: 700; }
.referral-rate-table strong { color: var(--muted); font-size: 13px; }
.referral-rate-table em { color: var(--primary); font-size: 13px; font-style: normal; font-weight: 800; text-align: right; }

.referral-action-row { display: grid; grid-template-columns: 1fr 2fr; gap: 14px; margin-bottom: 20px; }
.referral-action-card { background: var(--panel); border: 1px solid var(--border); border-radius: 12px; padding: 16px 20px; }
.referral-action-card h3 { font-size: 13px; color: var(--muted); margin-bottom: 10px; }
.referral-inline-form { display: flex; gap: 8px; }
.referral-inline-form input { flex: 1; }
.referral-inline-form--wide input:first-child { max-width: 140px; }

.referral-tabs { display: flex; gap: 4px; margin-bottom: 2px; }
.referral-tabs button { padding: 10px 20px; font-size: 13px; border-radius: 8px 8px 0 0; background: rgba(255,255,255,0.03); border: 1px solid var(--border); border-bottom: none; color: var(--muted); cursor: pointer; transition: all 0.15s; }
.referral-tabs button.active { background: rgba(255,255,255,0.07); color: var(--primary); }

.referral-table-wrap { background: var(--panel); border: 1px solid var(--border); border-radius: 0 12px 12px 12px; overflow: hidden; margin-bottom: 24px; }
.referral-table-head { display: grid; padding: 12px 18px; background: rgba(255,255,255,0.04); font-size: 11px; color: var(--muted); font-weight: 800; text-transform: uppercase; letter-spacing: 0.3px; }
.referral-table-row { display: grid; padding: 12px 18px; border-top: 1px solid rgba(255,255,255,0.06); font-size: 13px; color: var(--text-dim); align-items: center; }
.referral-mini-head,
.referral-mini-row { display: grid; align-items: center; gap: 12px; padding: 10px 0; color: var(--muted); font-size: 12px; }
.referral-mini-head { border-bottom: 1px solid var(--border); font-weight: 800; }
.referral-mini-row { color: var(--text-dim); border-bottom: 1px solid rgba(255,255,255,0.06); }
.referral-grid--invitees { grid-template-columns: 1fr 60px 1fr 1fr 1fr; gap: 12px; }
.referral-grid--commissions { grid-template-columns: 1fr 60px 1fr 1fr 1fr 60px 1fr 80px; gap: 10px; }
.referral-grid--withdrawals { grid-template-columns: 1fr 1fr 80px 1fr 1fr 80px; gap: 10px; }
.referral-addr { font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.referral-empty { padding: 40px; text-align: center; color: var(--muted); font-size: 14px; }
.referral-empty--compact { padding: 52px 0; }
.text-green { color: #34d399; }

@media (max-width: 900px) {
  .referral-overview-card,
  .referral-main-grid { grid-template-columns: 1fr; }
  .referral-overview-stat { border-right: 0; border-bottom: 1px solid var(--border); }
  .referral-action-row { grid-template-columns: 1fr; }
}
</style>
