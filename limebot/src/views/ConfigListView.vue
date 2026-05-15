<!-- 配置中心页，管理系统参数、用户默认跟单配置、地址专属配置和命名模板。 -->
<script setup>
import { computed, onMounted, reactive, ref } from 'vue'
import { RouterLink } from 'vue-router'

const defaultSystemConfig = {
  pingSecs: '20',
  followWorkers: '2',
  priceBuffer: '0',
  maxCopyPrice: '-',
  feeRateBps: '1000',
}

const defaultSimpleConfig = {
  targetUser: '',
  forwardFollow: true,
  followBuy: true,
  followSell: true,
  maxTotalSpend: '1000',
  dailyOrderLimit: '50',
  minuteOrderLimit: '5',
  maxTokenSpend: '1000',
  ratioMode: true,
  copyRatio: '50',
  fixedAmount: '1',
  minBuyAmount: '5',
  maxBuyAmount: '-',
  slippagePct: '0',
  tpSlEnabled: false,
  percentMode: true,
  takeProfitPct: '30',
  stopLossPct: '20',
}

const defaultProConfig = {
  targetWallet: '',
  amountMode: 'ratio',
  fixedAmount: '25',
  copyRatio: '35',
  maxSlippagePct: '4',
}

const configs = ref([])
const isLoading = ref(false)
const isSaving = ref(false)
const toast = ref('')
const error = ref('')
const editingId = ref(null)
const editingName = ref('')

const systemForm = reactive({ ...defaultSystemConfig })
const addressForm = reactive({
  targetUser: '',
  configType: 'simple',
  name: '',
})

const defaultConfigs = computed(() => configs.value.filter((config) => configScope(config) === 'user_default'))
const addressConfigs = computed(() => configs.value.filter((config) => configScope(config) === 'address'))
const profileConfigs = computed(() => configs.value.filter((config) => configScope(config) === 'profile'))

function configScope(config) {
  return config.scope || 'profile'
}

function showToast(msg) {
  toast.value = msg
  setTimeout(() => (toast.value = ''), 2200)
}

async function readJson(response) {
  const data = await response.json().catch(() => ({}))
  if (!response.ok) {
    throw new Error(data.error || '请求失败')
  }
  return data
}

function maskAddress(value) {
  if (!value) return '-'
  return value.length > 12 ? `${value.slice(0, 6)}...${value.slice(-4)}` : value
}

function typeLabel(type) {
  if (type === 'pro') return 'PRO'
  if (type === 'system') return '系统'
  return '普通'
}

function validateAddress(value) {
  return /^0x[a-fA-F0-9]{40}$/.test(String(value).trim())
}

function applySystemConfig(config) {
  Object.assign(systemForm, defaultSystemConfig)
  if (config?.configJson) {
    Object.keys(defaultSystemConfig).forEach((key) => {
      if (Object.prototype.hasOwnProperty.call(config.configJson, key)) {
        systemForm[key] = config.configJson[key]
      }
    })
  }
}

async function loadConfigs() {
  isLoading.value = true
  error.value = ''
  try {
    const data = await readJson(await fetch('/api/configs/named'))
    configs.value = data.configs || []
    applySystemConfig(configs.value.find((config) => configScope(config) === 'system'))
  } catch (e) {
    error.value = e.message || '读取配置失败'
    configs.value = []
    showToast(error.value)
  } finally {
    isLoading.value = false
  }
}

async function saveSystemConfig() {
  isSaving.value = true
  try {
    await readJson(
      await fetch('/api/configs/named', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          name: '系统参数配置',
          configType: 'system',
          scope: 'system',
          configJson: { ...systemForm },
        }),
      }),
    )
    showToast('系统参数已保存')
    loadConfigs()
  } catch (e) {
    showToast(e.message || '保存失败')
  } finally {
    isSaving.value = false
  }
}

async function createDefaultConfig(type = 'simple') {
  const configJson = type === 'simple' ? { ...defaultSimpleConfig } : { ...defaultProConfig }
  isSaving.value = true
  try {
    await readJson(
      await fetch('/api/configs/named', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          name: type === 'pro' ? '默认 PRO 配置' : '默认普通配置',
          configType: type,
          scope: 'user_default',
          configJson,
        }),
      }),
    )
    showToast('默认配置已创建')
    loadConfigs()
  } catch (e) {
    showToast(e.message || '创建失败')
  } finally {
    isSaving.value = false
  }
}

function defaultSourceConfig(type) {
  const matched = defaultConfigs.value.find((config) => config.configType === type)
  if (matched?.configJson) return { ...matched.configJson }
  return type === 'simple' ? { ...defaultSimpleConfig } : { ...defaultProConfig }
}

async function createAddressConfig() {
  const targetUser = addressForm.targetUser.trim()
  if (!validateAddress(targetUser)) {
    showToast('请输入合法 0x 地址')
    return
  }

  const configJson = defaultSourceConfig(addressForm.configType)
  configJson.targetUser = targetUser
  configJson.targetWallet = targetUser

  isSaving.value = true
  try {
    await readJson(
      await fetch('/api/configs/named', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          name: addressForm.name.trim() || `地址配置 ${maskAddress(targetUser)}`,
          configType: addressForm.configType,
          scope: 'address',
          targetUser,
          configJson,
        }),
      }),
    )
    addressForm.targetUser = ''
    addressForm.name = ''
    showToast('地址专属配置已创建')
    loadConfigs()
  } catch (e) {
    showToast(e.message || '创建失败')
  } finally {
    isSaving.value = false
  }
}

async function deleteConfig(id) {
  if (!confirm('确定要删除此配置吗？')) return
  try {
    await readJson(await fetch(`/api/configs/named/${id}`, { method: 'DELETE' }))
    configs.value = configs.value.filter((config) => config.id !== id)
    showToast('已删除')
  } catch (e) {
    showToast(e.message || '删除失败')
  }
}

function startEdit(config) {
  editingId.value = config.id
  editingName.value = config.name
}

async function saveEdit(config) {
  const name = editingName.value.trim()
  if (!name) {
    editingId.value = null
    return
  }

  try {
    await readJson(
      await fetch('/api/configs/named', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          id: config.id,
          name,
          configType: config.configType,
          scope: configScope(config),
          targetUser: config.targetUser,
          configJson: config.configJson,
        }),
      }),
    )
    config.name = name
    showToast('名称已修改')
  } catch (e) {
    showToast(e.message || '保存失败')
  } finally {
    editingId.value = null
  }
}

function cancelEdit() {
  editingId.value = null
}

onMounted(loadConfigs)
</script>

<template>
  <div class="config-list-page">
    <div class="task-page__tabs">
      <nav class="module-subnav" aria-label="任务模块导航">
        <RouterLink to="/tasks" class="module-subnav__item">任务</RouterLink>
        <RouterLink to="/settings" class="module-subnav__item module-subnav__item--active">配置</RouterLink>
      </nav>
    </div>

    <header class="page-header">
      <div>
        <p class="eyebrow">Settings</p>
        <h1 class="page-title">配置</h1>
        <p class="page-subtitle">系统参数、默认跟单配置、地址专属配置会在启动跟单时按顺序合并。</p>
      </div>
    </header>

    <div class="config-grid">
      <section class="config-card">
        <div class="card-header card-header--split">
          <div>
            <h2>系统参数配置</h2>
            <p>用于所有跟单 runtime 的基础参数，先于默认配置和地址配置读取。</p>
          </div>
          <button type="button" class="settings-save-btn settings-save-btn--dirty" :disabled="isSaving" @click="saveSystemConfig">
            保存系统参数
          </button>
        </div>
        <div class="system-config-grid">
          <label>
            <span>心跳间隔</span>
            <input v-model="systemForm.pingSecs" class="settings-input" type="text" inputmode="numeric" />
            <small>秒</small>
          </label>
          <label>
            <span>并发 worker</span>
            <input v-model="systemForm.followWorkers" class="settings-input" type="text" inputmode="numeric" />
            <small>个</small>
          </label>
          <label>
            <span>价格缓冲</span>
            <input v-model="systemForm.priceBuffer" class="settings-input" type="text" inputmode="decimal" />
            <small>USD</small>
          </label>
          <label>
            <span>最大跟单价格</span>
            <input v-model="systemForm.maxCopyPrice" class="settings-input" type="text" inputmode="decimal" />
            <small>- 表示不限制</small>
          </label>
          <label>
            <span>手续费率</span>
            <input v-model="systemForm.feeRateBps" class="settings-input" type="text" inputmode="numeric" />
            <small>bps</small>
          </label>
        </div>
      </section>

      <section class="config-card">
        <div class="card-header card-header--split">
          <div>
            <h2>用户默认配置</h2>
            <p>用户针对所有跟单地址的默认配置。地址专属配置会先读取这里，再覆盖自己的字段。</p>
          </div>
          <div class="card-actions">
            <RouterLink to="/config/simple" class="settings-action-btn">编辑普通配置</RouterLink>
            <RouterLink to="/config/pro" class="settings-action-btn">编辑 PRO 配置</RouterLink>
          </div>
        </div>
        <div v-if="isLoading" class="empty-state">读取中...</div>
        <div v-else-if="!defaultConfigs.length" class="empty-state">
          暂无默认配置。
          <button type="button" class="settings-action-btn config-retry-btn" :disabled="isSaving" @click="createDefaultConfig('simple')">
            创建默认普通配置
          </button>
        </div>
        <div v-else class="config-table">
          <div class="table-head table-head--default">
            <span>配置名称</span>
            <span>类型</span>
            <span>更新时间</span>
            <span>操作</span>
          </div>
          <div v-for="config in defaultConfigs" :key="config.id" class="config-row config-row--default">
            <div class="config-name-cell">
              <template v-if="editingId === config.id">
                <div class="inline-editor">
                  <input v-model="editingName" class="inline-editor__input" @keyup.enter="saveEdit(config)" @keyup.esc="cancelEdit" autofocus />
                  <button class="inline-editor__btn inline-editor__btn--confirm" @click="saveEdit(config)">✓</button>
                  <button class="inline-editor__btn inline-editor__btn--cancel" @click="cancelEdit">×</button>
                </div>
              </template>
              <template v-else>
                <strong>{{ config.name }}</strong>
                <button class="icon-btn" @click="startEdit(config)">✎</button>
              </template>
            </div>
            <div><span class="type-badge" :class="config.configType === 'pro' ? 'type-badge--pro' : ''">{{ typeLabel(config.configType) }}</span></div>
            <div class="config-date-cell">{{ config.updatedAt }}</div>
            <div class="config-actions-cell">
              <button class="danger-link" @click="deleteConfig(config.id)">删除</button>
            </div>
          </div>
        </div>
      </section>

      <section class="config-card">
        <div class="card-header">
          <h2>特定地址跟单配置</h2>
          <p>创建时会先读取同类型默认配置，再写入目标地址。启动该地址跟单时会自动覆盖默认字段。</p>
        </div>
        <div class="address-create-row">
          <input v-model="addressForm.targetUser" class="settings-input settings-input--address" type="text" placeholder="目标地址 0x..." spellcheck="false" />
          <input v-model="addressForm.name" class="settings-input" type="text" placeholder="配置名称，可选" />
          <select v-model="addressForm.configType" class="settings-input">
            <option value="simple">普通</option>
            <option value="pro">PRO</option>
          </select>
          <button type="button" class="settings-save-btn settings-save-btn--dirty" :disabled="isSaving" @click="createAddressConfig">
            从默认配置创建
          </button>
        </div>
        <div v-if="!addressConfigs.length" class="empty-state">暂无地址专属配置。</div>
        <div v-else class="config-table">
          <div class="table-head">
            <span>配置名称</span>
            <span>类型</span>
            <span>目标地址</span>
            <span>更新时间</span>
            <span>操作</span>
          </div>
          <div v-for="config in addressConfigs" :key="config.id" class="config-row">
            <div class="config-name-cell">
              <template v-if="editingId === config.id">
                <div class="inline-editor">
                  <input v-model="editingName" class="inline-editor__input" @keyup.enter="saveEdit(config)" @keyup.esc="cancelEdit" autofocus />
                  <button class="inline-editor__btn inline-editor__btn--confirm" @click="saveEdit(config)">✓</button>
                  <button class="inline-editor__btn inline-editor__btn--cancel" @click="cancelEdit">×</button>
                </div>
              </template>
              <template v-else>
                <strong>{{ config.name }}</strong>
                <button class="icon-btn" @click="startEdit(config)">✎</button>
              </template>
            </div>
            <div><span class="type-badge" :class="config.configType === 'pro' ? 'type-badge--pro' : ''">{{ typeLabel(config.configType) }}</span></div>
            <div class="address-cell">{{ maskAddress(config.targetUser) }}</div>
            <div class="config-date-cell">{{ config.updatedAt }}</div>
            <div class="config-actions-cell">
              <button class="danger-link" @click="deleteConfig(config.id)">删除</button>
            </div>
          </div>
        </div>
      </section>

      <section class="config-card">
        <div class="card-header">
          <h2>命名配置模板</h2>
          <p>从普通配置或 PRO 配置页面保存的策略模板，可用于快速导入。</p>
        </div>
        <div v-if="error" class="empty-state">
          {{ error }}
          <button type="button" class="settings-action-btn config-retry-btn" @click="loadConfigs">重试</button>
        </div>
        <div v-else-if="!profileConfigs.length" class="empty-state">
          暂无命名模板。
          <small>在跟单页面点击“保存到配置”后会显示在这里。</small>
        </div>
        <div v-else class="config-table">
          <div class="table-head table-head--default">
            <span>配置名称</span>
            <span>类型</span>
            <span>更新时间</span>
            <span>操作</span>
          </div>
          <div v-for="config in profileConfigs" :key="config.id" class="config-row config-row--default">
            <div class="config-name-cell">
              <template v-if="editingId === config.id">
                <div class="inline-editor">
                  <input v-model="editingName" class="inline-editor__input" @keyup.enter="saveEdit(config)" @keyup.esc="cancelEdit" autofocus />
                  <button class="inline-editor__btn inline-editor__btn--confirm" @click="saveEdit(config)">✓</button>
                  <button class="inline-editor__btn inline-editor__btn--cancel" @click="cancelEdit">×</button>
                </div>
              </template>
              <template v-else>
                <strong>{{ config.name }}</strong>
                <button class="icon-btn" @click="startEdit(config)">✎</button>
              </template>
            </div>
            <div><span class="type-badge" :class="config.configType === 'pro' ? 'type-badge--pro' : ''">{{ typeLabel(config.configType) }}</span></div>
            <div class="config-date-cell">{{ config.updatedAt }}</div>
            <div class="config-actions-cell">
              <button class="danger-link" @click="deleteConfig(config.id)">删除</button>
            </div>
          </div>
        </div>
      </section>
    </div>

    <transition name="toast-fade">
      <div v-if="toast" class="settings-toast">{{ toast }}</div>
    </transition>
  </div>
</template>

<style scoped>
.config-list-page {
  width: 100%;
  padding-bottom: 24px;
}

.page-header {
  margin-bottom: 28px;
}

.eyebrow {
  font-size: 11px;
  font-weight: 800;
  letter-spacing: 0.12em;
  text-transform: uppercase;
  color: var(--primary);
  margin-bottom: 8px;
}

.page-title {
  font-size: 30px;
  font-weight: 800;
  letter-spacing: -0.02em;
}

.page-subtitle {
  margin-top: 8px;
  color: var(--muted);
  font-size: 14px;
}

.config-grid {
  display: grid;
  gap: 20px;
}

.config-card {
  background: var(--panel);
  border: 1px solid var(--border);
  border-radius: 14px;
  overflow: hidden;
}

.card-header {
  padding: 20px 22px;
  border-bottom: 1px solid var(--border);
}

.card-header--split {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
}

.card-header h2 {
  font-size: 17px;
  font-weight: 700;
  margin-bottom: 6px;
}

.card-header p {
  font-size: 13px;
  color: var(--muted);
}

.card-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
}

.system-config-grid {
  display: grid;
  grid-template-columns: repeat(5, minmax(120px, 1fr));
  gap: 14px;
  padding: 18px 22px 22px;
}

.system-config-grid label {
  display: grid;
  gap: 7px;
}

.system-config-grid span,
.address-create-row span {
  font-size: 12px;
  color: var(--muted);
}

.system-config-grid small {
  color: var(--muted-2);
  font-size: 11px;
}

.address-create-row {
  display: grid;
  grid-template-columns: 1.7fr 1fr 140px auto;
  gap: 12px;
  padding: 18px 22px;
  border-bottom: 1px solid var(--border);
}

.config-table {
  width: 100%;
}

.table-head,
.config-row {
  display: grid;
  grid-template-columns: 1.6fr 0.8fr 1.1fr 1.1fr 0.7fr;
  align-items: center;
}

.table-head--default,
.config-row--default {
  grid-template-columns: 1.8fr 0.8fr 1.2fr 0.7fr;
}

.table-head {
  min-height: 44px;
  padding: 0 22px;
  background: var(--panel-2);
  color: var(--muted);
  font-size: 12px;
  font-weight: 700;
}

.config-row {
  min-height: 64px;
  padding: 0 22px;
  border-top: 1px solid var(--border);
  font-size: 14px;
}

.config-row:hover {
  background: rgba(255, 255, 255, 0.02);
}

.config-name-cell {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.config-name-cell strong {
  font-size: 14px;
  font-weight: 650;
}

.address-cell {
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
  color: var(--muted);
  font-size: 13px;
}

.icon-btn {
  background: transparent;
  border: 0;
  color: var(--muted-2);
  cursor: pointer;
  padding: 4px;
  border-radius: 6px;
}

.icon-btn:hover {
  background: var(--panel-2);
  color: var(--text);
}

.type-badge {
  display: inline-flex;
  align-items: center;
  height: 24px;
  padding: 0 9px;
  border-radius: 999px;
  border: 1px solid var(--border);
  color: var(--muted);
  font-size: 12px;
  font-weight: 700;
}

.type-badge--pro {
  border-color: rgba(34, 199, 130, 0.32);
  color: var(--primary);
}

.config-date-cell {
  color: var(--muted);
  font-size: 13px;
}

.danger-link {
  background: transparent;
  border: 1px solid transparent;
  color: var(--muted);
  font-size: 13px;
  font-weight: 600;
  cursor: pointer;
  padding: 6px 10px;
  border-radius: 8px;
}

.danger-link:hover {
  color: var(--danger);
  border-color: rgba(239, 68, 68, 0.24);
  background: rgba(239, 68, 68, 0.08);
}

.empty-state {
  padding: 34px 22px;
  text-align: center;
  color: var(--muted);
  font-size: 14px;
}

.empty-state small {
  display: block;
  margin-top: 8px;
  color: var(--muted-2);
  font-size: 12px;
}

.config-retry-btn {
  margin: 12px auto 0;
}

.inline-editor {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
}

.inline-editor__input {
  flex: 0 0 180px;
}

.inline-editor__btn {
  width: 34px;
  height: 34px;
  border-radius: 8px;
  border: 1px solid var(--border);
  background: var(--panel-2);
  color: var(--text);
  cursor: pointer;
}

.inline-editor__btn--confirm {
  background: var(--primary);
  border-color: var(--primary);
  color: #04110b;
}

@media (max-width: 900px) {
  .card-header--split {
    align-items: flex-start;
    flex-direction: column;
  }

  .system-config-grid,
  .address-create-row {
    grid-template-columns: 1fr;
  }

  .table-head,
  .config-row,
  .table-head--default,
  .config-row--default {
    grid-template-columns: 1fr;
    gap: 8px;
    padding: 14px 18px;
  }

  .table-head {
    display: none;
  }
}
</style>
