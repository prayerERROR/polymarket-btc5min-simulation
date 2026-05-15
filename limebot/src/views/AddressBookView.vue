<!-- 收藏地址页，管理用户保存的聪明钱地址，并支持一键进入跟单配置。 -->
<script setup>
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import ConnectGate from '../components/ConnectGate.vue'

const router = useRouter()
const authToken = ref(localStorage.getItem('folo_token') || '')
const isLoggedIn = computed(() => !!authToken.value)
const isLoading = ref(false)
const error = ref('')
const toast = ref('')
const items = ref([])

const form = ref({
  address: '',
  label: '',
  notes: '',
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
    'Content-Type': 'application/json',
  }
}

function showToast(message) {
  toast.value = message
  window.setTimeout(() => {
    if (toast.value === message) toast.value = ''
  }, 2800)
}

function shortAddress(address) {
  if (!address || address.length < 12) return address
  return `${address.slice(0, 6)}...${address.slice(-4)}`
}

async function apiJson(response, fallbackMessage) {
  const data = await response.json().catch(() => ({}))
  if (!response.ok) {
    throw new Error(data.error || fallbackMessage)
  }
  return data
}

async function loadSavedAddresses() {
  if (!authToken.value) return
  isLoading.value = true
  error.value = ''
  try {
    const response = await fetch('/api/saved-addresses', {
      headers: authHeaders(),
    })
    const data = await apiJson(response, '读取收藏地址失败')
    items.value = data.items || []
  } catch (err) {
    error.value = err.message || '读取收藏地址失败'
  } finally {
    isLoading.value = false
  }
}

async function saveAddress() {
  if (!form.value.address.trim()) {
    showToast('请输入要收藏的钱包地址')
    return
  }
  try {
    const response = await fetch('/api/saved-addresses', {
      method: 'POST',
      headers: authHeaders(),
      body: JSON.stringify(form.value),
    })
    await apiJson(response, '保存收藏地址失败')
    form.value = { address: '', label: '', notes: '' }
    showToast('地址已收藏')
    await loadSavedAddresses()
  } catch (err) {
    showToast(err.message || '保存收藏地址失败')
  }
}

async function removeAddress(id) {
  try {
    const response = await fetch(`/api/saved-addresses/${id}`, {
      method: 'DELETE',
      headers: authHeaders(),
    })
    await apiJson(response, '删除收藏地址失败')
    showToast('地址已移除')
    await loadSavedAddresses()
  } catch (err) {
    showToast(err.message || '删除收藏地址失败')
  }
}

function openFollow(address) {
  router.push(`/config/simple?target=${encodeURIComponent(address)}`)
}

onMounted(loadSavedAddresses)
</script>

<template>
  <ConnectGate
    v-if="!isLoggedIn"
    title="连接钱包以继续"
    description="登录后就可以收藏聪明钱地址，后续一键进入跟单配置。"
    button-label="登录"
  />

  <section v-else class="page-stack">
    <article class="panel page-hero">
      <div class="section-head">
        <div>
          <p class="eyebrow">Saved Addresses</p>
          <h1 class="section-title">收藏地址</h1>
          <p class="section-copy">把值得跟踪的钱包先收进来，后面切换跟单目标会快很多。</p>
        </div>
      </div>
    </article>

    <article class="panel">
      <div class="section-head">
        <div>
          <h2 class="section-title section-title--small">新增收藏</h2>
          <p class="section-copy">支持从聪明钱列表收藏，也支持手动录入。</p>
        </div>
      </div>

      <div class="saved-form">
        <input v-model="form.address" class="settings-input settings-input--address" type="text" placeholder="目标钱包地址 0x..." />
        <input v-model="form.label" class="settings-input" type="text" placeholder="备注名称，例如 BTC 鲸鱼" />
        <input v-model="form.notes" class="settings-input" type="text" placeholder="可选备注" />
        <button class="settings-save-btn settings-save-btn--dirty" type="button" @click="saveAddress">收藏地址</button>
      </div>
    </article>

    <article class="panel">
      <div class="section-head">
        <div>
          <h2 class="section-title section-title--small">我的收藏</h2>
          <p class="section-copy">这里的地址会跟着当前账户走，不再是静态演示数据。</p>
        </div>
        <button class="btn-secondary" type="button" @click="loadSavedAddresses">
          {{ isLoading ? '刷新中...' : '刷新' }}
        </button>
      </div>

      <div v-if="error" class="empty-state">{{ error }}</div>

      <div v-else class="address-table">
        <article v-for="item in items" :key="item.id" class="address-card">
          <div class="address-card__head">
            <div>
              <strong>{{ item.label }}</strong>
              <span>{{ shortAddress(item.address) }}</span>
            </div>
            <span class="status-pill status-pill--live">{{ item.source || 'manual' }}</span>
          </div>

          <div class="tag-row">
            <span class="soft-chip">完整地址 {{ item.address }}</span>
            <span v-if="item.notes" class="soft-chip">{{ item.notes }}</span>
            <span class="soft-chip">更新时间 {{ item.updatedAt }}</span>
          </div>

          <div class="task-row-actions">
            <button class="task-btn task-btn--primary" type="button" @click="openFollow(item.address)">去跟单</button>
            <button class="task-btn" type="button" @click="router.push(`/smart-money?q=${encodeURIComponent(item.address)}`)">去聪明钱页</button>
            <button class="task-btn" type="button" @click="removeAddress(item.id)">移除</button>
          </div>
        </article>

        <article v-if="!items.length && !isLoading" class="address-card">
          <div class="address-card__head">
            <div>
              <strong>还没有收藏地址</strong>
              <span>可以在聪明钱列表里直接点收藏，也可以在这里手动添加。</span>
            </div>
          </div>
        </article>
      </div>
    </article>

    <transition name="toast-fade">
      <div v-if="toast" class="settings-toast">{{ toast }}</div>
    </transition>
  </section>
</template>

<style scoped>
.saved-form {
  display: grid;
  grid-template-columns: 1.3fr 0.8fr 0.8fr auto;
  gap: 12px;
}

.task-row-actions {
  margin-top: 16px;
  display: flex;
  gap: 10px;
  flex-wrap: wrap;
}

@media (max-width: 980px) {
  .saved-form {
    grid-template-columns: 1fr;
  }
}
</style>
