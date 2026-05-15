<script setup>
import { computed, onMounted, reactive, ref } from 'vue'

const token = ref(localStorage.getItem('folo_admin_token') || '')
const isAuthed = computed(() => !!token.value)
const isLoading = ref(false)
const error = ref('')
const toast = ref('')
const users = ref([])
const selectedUserId = ref(null)
const detail = ref(null)

const loginForm = reactive({
  username: 'folobot',
  password: '',
})

const filters = reactive({
  search: '',
  status: 'all',
})

function authHeaders() {
  return {
    Authorization: `Bearer ${token.value}`,
    'Content-Type': 'application/json',
  }
}

async function api(res) {
  const data = await res.json().catch(() => ({}))
  if (!res.ok) {
    if (res.status === 401) {
      logout(false)
    }
    if (res.status === 405) {
      throw new Error('后台接口还没生效，请重启后端服务后再登录。')
    }
    if (res.status === 502 || res.status === 503 || res.status === 504) {
      throw new Error('后端服务没有连上，请确认 follow3 已启动在 8090。')
    }
    throw new Error(data.error || `请求失败（HTTP ${res.status}）`)
  }
  return data
}

function money(value) {
  const num = Number(value ?? 0)
  return Number.isFinite(num) ? num.toFixed(2) : '0.00'
}

function short(value) {
  if (!value) return '-'
  return value.length > 16 ? `${value.slice(0, 8)}...${value.slice(-6)}` : value
}

async function login() {
  isLoading.value = true
  error.value = ''
  try {
    const data = await api(await fetch('/api/admin/login', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(loginForm),
    }))
    token.value = data.token
    localStorage.setItem('folo_admin_token', data.token)
    await loadUsers()
  } catch (err) {
    error.value = err.message || '登录失败'
  } finally {
    isLoading.value = false
  }
}

function logout(clearMessage = true) {
  token.value = ''
  localStorage.removeItem('folo_admin_token')
  users.value = []
  detail.value = null
  selectedUserId.value = null
  if (clearMessage) {
    error.value = ''
    toast.value = ''
  }
}

async function loadUsers() {
  if (!token.value) return
  isLoading.value = true
  error.value = ''
  try {
    const params = new URLSearchParams({
      pageSize: '200',
      status: filters.status,
    })
    if (filters.search.trim()) {
      params.set('search', filters.search.trim())
    }
    const data = await api(await fetch(`/api/admin/users?${params}`, {
      headers: authHeaders(),
    }))
    users.value = data.users || []
    if (!selectedUserId.value && users.value.length) {
      await selectUser(users.value[0].id)
    } else if (selectedUserId.value) {
      await selectUser(selectedUserId.value)
    }
  } catch (err) {
    error.value = err.message || '加载用户失败'
  } finally {
    isLoading.value = false
  }
}

async function selectUser(id) {
  selectedUserId.value = id
  error.value = ''
  try {
    detail.value = await api(await fetch(`/api/admin/users/${id}?limit=120`, {
      headers: authHeaders(),
    }))
  } catch (err) {
    error.value = err.message || '加载用户详情失败'
  }
}

async function setStatus(user, status) {
  const action = status === 'banned' ? '封禁' : '解封'
  if (!window.confirm(`确定要${action}用户 #${user.id} 吗？`)) return
  isLoading.value = true
  error.value = ''
  try {
    const data = await api(await fetch(`/api/admin/users/${user.id}/status`, {
      method: 'POST',
      headers: authHeaders(),
      body: JSON.stringify({ status }),
    }))
    toast.value = data.stopped ? `${action}成功，已停止该用户正在运行的跟单。` : `${action}成功。`
    await loadUsers()
  } catch (err) {
    error.value = err.message || `${action}失败`
  } finally {
    isLoading.value = false
  }
}

onMounted(() => {
  if (token.value) {
    loadUsers()
  }
})
</script>

<template>
  <main class="admin-page">
    <section v-if="!isAuthed" class="admin-login">
      <div class="admin-login__panel">
        <div>
          <p class="eyebrow">Folo Admin</p>
          <h1>后台管理</h1>
        </div>
        <form class="admin-login__form" @submit.prevent="login">
          <label>
            <span>账号</span>
            <input v-model.trim="loginForm.username" autocomplete="username" />
          </label>
          <label>
            <span>密码</span>
            <input v-model="loginForm.password" type="password" autocomplete="current-password" autofocus />
          </label>
          <button type="submit" :disabled="isLoading">{{ isLoading ? '登录中...' : '登录' }}</button>
        </form>
        <p v-if="error" class="admin-error">{{ error }}</p>
      </div>
    </section>

    <section v-else class="admin-shell">
      <header class="admin-header">
        <div>
          <p class="eyebrow">Folo Admin</p>
          <h1>账号管理</h1>
        </div>
        <div class="admin-header__actions">
          <button type="button" class="admin-btn" @click="loadUsers" :disabled="isLoading">刷新</button>
          <button type="button" class="admin-btn admin-btn--ghost" @click="logout()">退出</button>
        </div>
      </header>

      <p v-if="toast" class="admin-toast">{{ toast }}</p>
      <p v-if="error" class="admin-error">{{ error }}</p>

      <div class="admin-layout">
        <aside class="admin-users">
          <div class="admin-filters">
            <input v-model.trim="filters.search" placeholder="搜索账号、钱包、邀请码" @keyup.enter="loadUsers" />
            <select v-model="filters.status" @change="loadUsers">
              <option value="all">全部状态</option>
              <option value="active">正常</option>
              <option value="banned">已封禁</option>
            </select>
            <button type="button" class="admin-btn" @click="loadUsers" :disabled="isLoading">查询</button>
          </div>

          <button
            v-for="user in users"
            :key="user.id"
            type="button"
            class="admin-user-row"
            :class="{ 'admin-user-row--active': selectedUserId === user.id }"
            @click="selectUser(user.id)"
          >
            <span>
              <strong>#{{ user.id }} {{ user.displayName }}</strong>
              <small>{{ user.telegramUsername || user.email || short(user.walletAddress) }}</small>
            </span>
            <em :class="user.status === 'banned' ? 'status-banned' : 'status-active'">
              {{ user.status === 'banned' ? '封禁' : '正常' }}
            </em>
          </button>
          <div v-if="!users.length" class="admin-empty">暂无账号</div>
        </aside>

        <section v-if="detail" class="admin-detail">
          <article class="admin-panel">
            <div class="admin-panel__head">
              <div>
                <h2>#{{ detail.user.id }} {{ detail.user.displayName }}</h2>
                <p>{{ detail.user.telegramUsername || detail.user.email || '未绑定社交账号' }}</p>
              </div>
              <div class="admin-actions">
                <button
                  v-if="detail.user.status !== 'banned'"
                  type="button"
                  class="admin-btn admin-btn--danger"
                  @click="setStatus(detail.user, 'banned')"
                >
                  封禁账号
                </button>
                <button
                  v-else
                  type="button"
                  class="admin-btn"
                  @click="setStatus(detail.user, 'active')"
                >
                  解封账号
                </button>
              </div>
            </div>

            <div class="admin-metrics">
              <div><span>交易记录</span><strong>{{ detail.user.tradeCount }}</strong></div>
              <div><span>交易额</span><strong>${{ money(detail.user.tradeValueUsdc) }}</strong></div>
              <div><span>钱包</span><strong>{{ detail.user.walletCount }}</strong></div>
              <div><span>任务</span><strong>{{ detail.user.taskCount }}</strong></div>
            </div>

            <div class="admin-info-grid">
              <span>状态</span><strong>{{ detail.user.status }}</strong>
              <span>登录钱包</span><strong>{{ detail.user.walletAddress || '-' }}</strong>
              <span>Owner</span><strong>{{ detail.user.ownerAddress || '-' }}</strong>
              <span>Deposit Wallet</span><strong>{{ detail.user.depositWalletAddress || '-' }}</strong>
              <span>邀请码</span><strong>{{ detail.user.referralCode || '-' }}</strong>
              <span>邀请人 ID</span><strong>{{ detail.user.referredBy || '-' }}</strong>
              <span>创建时间</span><strong>{{ detail.user.createdAt || '-' }}</strong>
              <span>最近登录</span><strong>{{ detail.user.lastLoginAt || '-' }}</strong>
            </div>
          </article>

          <article class="admin-panel">
            <div class="admin-panel__head">
              <h2>钱包</h2>
            </div>
            <div class="admin-table">
              <div class="admin-table__head admin-wallet-grid">
                <span>名称</span><span>Wallet ID</span><span>Owner</span><span>Polymarket</span><span>状态</span>
              </div>
              <div v-for="wallet in detail.wallets" :key="wallet.id" class="admin-table__row admin-wallet-grid">
                <span>{{ wallet.name }}</span><span>{{ short(wallet.id) }}</span><span>{{ short(wallet.ownerAddress) }}</span><span>{{ short(wallet.polymarketWallet) }}</span><span>{{ wallet.deployState || '-' }}</span>
              </div>
              <div v-if="!detail.wallets.length" class="admin-empty">暂无钱包</div>
            </div>
          </article>

          <article class="admin-panel">
            <div class="admin-panel__head">
              <h2>任务</h2>
            </div>
            <div class="admin-table">
              <div class="admin-table__head admin-task-grid">
                <span>任务</span><span>目标地址</span><span>钱包</span><span>金额</span><span>状态</span>
              </div>
              <div v-for="task in detail.tasks" :key="task.taskId" class="admin-table__row admin-task-grid">
                <span>{{ task.name }}</span><span>{{ short(task.targetUser) }}</span><span>{{ short(task.walletId) }}</span><span>{{ task.fixedAmount || task.copyRatio }}</span><span>{{ task.status }}</span>
              </div>
              <div v-if="!detail.tasks.length" class="admin-empty">暂无任务</div>
            </div>
          </article>

          <article class="admin-panel">
            <div class="admin-panel__head">
              <h2>下单记录</h2>
            </div>
            <div class="admin-table">
              <div class="admin-table__head admin-trade-grid">
                <span>时间</span><span>目标</span><span>方向</span><span>价格</span><span>数量</span><span>金额</span><span>订单</span><span>状态</span>
              </div>
              <div v-for="trade in detail.trades" :key="trade.id" class="admin-table__row admin-trade-grid">
                <span>{{ trade.createdAt }}</span><span>{{ short(trade.targetUser) }}</span><span>{{ trade.side || '-' }}</span><span>{{ trade.followPrice || '-' }}</span><span>{{ trade.followSize || '-' }}</span><span>${{ money(trade.tradeValueUsdc) }}</span><span>{{ short(trade.orderId) }}</span><span>{{ trade.orderStatus || trade.status }}</span>
              </div>
              <div v-if="!detail.trades.length" class="admin-empty">暂无下单记录</div>
            </div>
          </article>
        </section>
      </div>
    </section>
  </main>
</template>

<style scoped>
.admin-page {
  min-height: 100vh;
  background: #050607;
  color: #e5e7eb;
}

.admin-login {
  min-height: 100vh;
  display: grid;
  place-items: center;
  padding: 24px;
}

.admin-login__panel {
  width: min(420px, 100%);
  border: 1px solid #27272a;
  border-radius: 8px;
  background: #18181b;
  padding: 28px;
}

.eyebrow {
  margin: 0 0 8px;
  color: #22c782;
  font-size: 13px;
  font-weight: 700;
}

h1,
h2,
p {
  margin-top: 0;
}

.admin-login__panel h1,
.admin-header h1 {
  margin-bottom: 0;
  font-size: 28px;
}

.admin-login__form,
.admin-filters {
  display: grid;
  gap: 12px;
}

.admin-login__form {
  margin-top: 24px;
}

label {
  display: grid;
  gap: 8px;
  color: #a1a1aa;
  font-size: 13px;
}

input,
select {
  width: 100%;
  height: 42px;
  border: 1px solid #3f3f46;
  border-radius: 8px;
  background: #080b0f;
  color: #e5e7eb;
  padding: 0 12px;
  outline: none;
}

input:focus,
select:focus {
  border-color: #22c782;
}

.admin-login__form button,
.admin-btn {
  height: 40px;
  border: 1px solid transparent;
  border-radius: 8px;
  background: #22c782;
  color: #06120d;
  font-weight: 800;
  cursor: pointer;
  padding: 0 14px;
}

.admin-btn--ghost {
  border-color: #3f3f46;
  background: transparent;
  color: #e5e7eb;
}

.admin-btn--danger {
  background: #ef4444;
  color: #fff;
}

button:disabled {
  opacity: 0.6;
  cursor: wait;
}

.admin-shell {
  padding: 24px;
}

.admin-header,
.admin-panel__head,
.admin-header__actions,
.admin-actions {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.admin-layout {
  display: grid;
  grid-template-columns: 360px minmax(0, 1fr);
  gap: 18px;
  align-items: start;
}

.admin-users,
.admin-panel {
  border: 1px solid #27272a;
  border-radius: 8px;
  background: #18181b;
}

.admin-users {
  padding: 14px;
  position: sticky;
  top: 16px;
  max-height: calc(100vh - 48px);
  overflow: auto;
}

.admin-user-row {
  width: 100%;
  margin-top: 10px;
  border: 1px solid #27272a;
  border-radius: 8px;
  background: #111113;
  color: #e5e7eb;
  padding: 12px;
  display: flex;
  justify-content: space-between;
  gap: 12px;
  text-align: left;
  cursor: pointer;
}

.admin-user-row--active {
  border-color: #22c782;
}

.admin-user-row strong,
.admin-user-row small {
  display: block;
}

.admin-user-row small,
.admin-panel__head p {
  margin: 4px 0 0;
  color: #9ca3af;
}

.status-active,
.status-banned {
  font-style: normal;
  font-weight: 800;
}

.status-active {
  color: #22c782;
}

.status-banned {
  color: #f87171;
}

.admin-detail {
  display: grid;
  gap: 18px;
}

.admin-panel {
  padding: 18px;
}

.admin-panel h2 {
  margin-bottom: 0;
  font-size: 20px;
}

.admin-metrics {
  margin-top: 18px;
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  border: 1px solid #27272a;
  border-radius: 8px;
  overflow: hidden;
}

.admin-metrics div {
  padding: 14px;
  border-right: 1px solid #27272a;
}

.admin-metrics div:last-child {
  border-right: none;
}

.admin-metrics span,
.admin-info-grid span {
  display: block;
  color: #9ca3af;
  font-size: 12px;
}

.admin-metrics strong {
  display: block;
  margin-top: 6px;
  font-size: 22px;
}

.admin-info-grid {
  margin-top: 18px;
  display: grid;
  grid-template-columns: 140px minmax(0, 1fr);
  gap: 10px 14px;
  word-break: break-all;
}

.admin-table {
  margin-top: 14px;
  overflow: auto;
}

.admin-table__head,
.admin-table__row {
  min-width: 900px;
  display: grid;
  gap: 12px;
  padding: 10px 0;
  border-bottom: 1px solid #27272a;
  align-items: center;
}

.admin-table__head {
  color: #9ca3af;
  font-size: 12px;
  font-weight: 700;
}

.admin-wallet-grid {
  grid-template-columns: 1fr 1.2fr 1.4fr 1.4fr 0.8fr;
}

.admin-task-grid {
  grid-template-columns: 1fr 1.5fr 1.1fr 0.8fr 0.8fr;
}

.admin-trade-grid {
  grid-template-columns: 1.2fr 1.2fr 0.5fr 0.6fr 0.6fr 0.7fr 1fr 0.8fr;
}

.admin-empty,
.admin-error,
.admin-toast {
  margin: 12px 0 0;
  padding: 12px;
  border-radius: 8px;
}

.admin-empty {
  color: #9ca3af;
}

.admin-error {
  border: 1px solid rgba(239, 68, 68, 0.3);
  background: rgba(239, 68, 68, 0.12);
  color: #fecaca;
}

.admin-toast {
  border: 1px solid rgba(34, 199, 130, 0.3);
  background: rgba(34, 199, 130, 0.12);
  color: #bbf7d0;
}

@media (max-width: 980px) {
  .admin-layout,
  .admin-metrics {
    grid-template-columns: 1fr;
  }

  .admin-users {
    position: static;
    max-height: none;
  }
}
</style>
