<!-- 普通跟单配置页，保存并启动适合快速使用的真实跟单参数。 -->
<script setup>
import { computed, onMounted, onUnmounted, reactive, ref } from 'vue'
import ConfirmModal from '../components/ConfirmModal.vue'
import KeywordModal from '../components/KeywordModal.vue'
import SettingsCard from '../components/SettingsCard.vue'
import SettingsPage from '../components/SettingsPage.vue'
import SettingsRow from '../components/SettingsRow.vue'
import TagSelector from '../components/TagSelector.vue'
import { clearDraft, loadDraft, saveDraft } from '../utils/formStorage'

const storageKey = 'limebot-simple-config'

const defaultForm = {
  targetUser: '',
  targetWallet: '',
  direction: 'forward',
  forwardFollow: true,
  followBuy: true,
  followSell: true,
  maxTotalSpend: '1000',
  dailyOrderLimit: '50',
  minuteOrderLimit: '5',
  maxTokenSpend: '1000',
  orderType: 'fok-limit',
  amountMode: 'ratio',
  ratioMode: true,
  copyRatio: '50',
  fixedAmount: '1',
  minBuyAmount: '5',
  maxBuyAmount: '-',
  slippagePct: '0',
  sourceRangeEnabled: false,
  minSourceAmount: '20',
  maxSourceAmount: '-',
  minBuyPrice: '0.15',
  maxBuyPrice: '0.85',
  sellOrderMode: 'market',
  maxSlippagePct: '4',
  maxPriceDiff: '0.02',
  limitTimeoutSecs: '8',
  retryTimes: '0',
  tpSlEnabled: false,
  autoSellMode: 'follow-source',
  tpSlCalcMode: 'percent',
  percentMode: true,
  takeProfitPct: '30',
  stopLossPct: '20',
  takeProfitSlippagePct: '30',
  balanceTakeProfitUsd: '300',
  balanceStopLossUsd: '50',
  marketMaxExposure: '180',
  concurrentLimit: '3',
  categories: ['全部'],
  durations: [],
  sourceTags: '',
  blacklistTags: '',
}

const orderTypeOptions = [
  { label: 'FOK', value: 'fok-limit' },
  { label: 'FAK', value: 'limit' },
  { label: 'GTC', value: 'market' },
]

const sellOrderOptions = [
  { label: '市价单', value: 'market' },
  { label: '限价单', value: 'limit' },
]

const tpSlModeOptions = [
  { label: '百分比', value: 'percent' },
  { label: '固定金额', value: 'fixed' },
]

const marketTagOptions = [
  { label: '全部', value: '全部' },
  { label: 'Crypto', value: 'Crypto' },
  { label: '5min', value: '5m' },
  { label: '15min', value: '15m' },
  { label: '1h', value: '1h' },
  { label: '4h', value: '4h' },
  { label: 'BTC', value: 'BTC' },
  { label: 'ETH', value: 'ETH' },
  { label: 'SOL', value: 'SOL' },
  { label: 'XRP', value: 'XRP' },
  { label: 'Sports', value: 'Sports' },
  { label: 'Politics', value: 'Politics' },
  { label: 'Weather', value: 'Weather' },
  { label: 'Other', value: 'Other' },
]

const durationValues = new Set(['5m', '15m', '1h', '4h'])

const form = reactive(structuredClone(defaultForm))
const compactMode = false
const configName = ref('默认配置')
const savedSnapshot = ref(JSON.stringify(defaultForm))
const toast = ref('')
const followStatus = ref({ running: false, targetUser: null, startedAtLocal: null })
const isSubmitting = ref(false)
const openSections = reactive({
  target: true,
  amount: true,
  tpSl: true,
  behavior: false,
  risk: false,
  frequency: false,
  sourceRange: false,
  sell: false,
  balance: false,
  market: false,
  keywords: false,
})
const keywordModal = ref('')

let toastTimer

function snapshotForm() {
  return JSON.stringify({ ...form })
}

function buildConfigPayload() {
  return {
    ...form,
    targetWallet: form.targetUser,
    direction: form.forwardFollow ? 'forward' : 'reverse',
    amountMode: form.ratioMode ? 'ratio' : 'fixed',
    minOrderAmount: form.minBuyAmount,
    maxOrderAmount: form.maxBuyAmount,
    accountMaxExposure: form.maxTotalSpend,
    outcomeMaxExposure: form.maxTokenSpend,
    autoSellMode: form.tpSlEnabled ? 'tp-sl' : 'follow-source',
    tpSlCalcMode: form.percentMode ? 'percent' : 'fixed',
  }
}

function normalizeDraft(draft) {
  const normalized = structuredClone(defaultForm)

  Object.keys(defaultForm).forEach((key) => {
    if (Object.prototype.hasOwnProperty.call(draft, key)) {
      normalized[key] = draft[key]
    }
  })

  if (!normalized.targetUser && draft.targetWallet) {
    normalized.targetUser = draft.targetWallet
  }
  normalized.targetWallet = normalized.targetUser
  normalized.direction = normalized.forwardFollow ? 'forward' : 'reverse'
  if (draft.direction) {
    normalized.direction = draft.direction
    normalized.forwardFollow = draft.direction !== 'reverse'
  }
  if (draft.amountMode) {
    normalized.amountMode = draft.amountMode
    normalized.ratioMode = draft.amountMode !== 'fixed'
  } else {
    normalized.amountMode = normalized.ratioMode ? 'ratio' : 'fixed'
  }
  if (Object.prototype.hasOwnProperty.call(draft, 'minOrderAmount') && !Object.prototype.hasOwnProperty.call(draft, 'minBuyAmount')) {
    normalized.minBuyAmount = draft.minOrderAmount
  }
  if (Object.prototype.hasOwnProperty.call(draft, 'maxOrderAmount') && !Object.prototype.hasOwnProperty.call(draft, 'maxBuyAmount')) {
    normalized.maxBuyAmount = draft.maxOrderAmount
  }
  if (Object.prototype.hasOwnProperty.call(draft, 'accountMaxExposure') && !Object.prototype.hasOwnProperty.call(draft, 'maxTotalSpend')) {
    normalized.maxTotalSpend = draft.accountMaxExposure
  }
  if (Object.prototype.hasOwnProperty.call(draft, 'outcomeMaxExposure') && !Object.prototype.hasOwnProperty.call(draft, 'maxTokenSpend')) {
    normalized.maxTokenSpend = draft.outcomeMaxExposure
  }
  if (Object.prototype.hasOwnProperty.call(draft, 'maxSlippagePct') && !Object.prototype.hasOwnProperty.call(draft, 'slippagePct')) {
    normalized.slippagePct = draft.maxSlippagePct
  }
  if (draft.autoSellMode) {
    normalized.tpSlEnabled = ['tp-sl', 'trailing'].includes(draft.autoSellMode)
  } else {
    normalized.autoSellMode = normalized.tpSlEnabled ? 'tp-sl' : 'follow-source'
  }
  if (draft.tpSlCalcMode) {
    normalized.percentMode = draft.tpSlCalcMode === 'percent'
  } else {
    normalized.tpSlCalcMode = normalized.percentMode ? 'percent' : 'fixed'
  }

  return normalized
}

const isForward = computed({
  get: () => form.forwardFollow,
  set: (value) => {
    form.forwardFollow = value
    form.direction = value ? 'forward' : 'reverse'
  },
})

const isRatioMode = computed({
  get: () => form.ratioMode,
  set: (value) => {
    form.ratioMode = value
    form.amountMode = value ? 'ratio' : 'fixed'
  },
})

const tpSlEnabled = computed({
  get: () => form.tpSlEnabled,
  set: (value) => {
    form.tpSlEnabled = value
    form.autoSellMode = value ? 'tp-sl' : 'follow-source'
  },
})

const tpSlCalcMode = computed({
  get: () => form.tpSlCalcMode,
  set: (value) => {
    form.tpSlCalcMode = value
    form.percentMode = value === 'percent'
  },
})

const marketTags = computed({
  get: () => [...form.categories, ...form.durations],
  set: (values) => {
    if (values.includes('全部')) {
      form.categories = ['全部']
      form.durations = []
      return
    }

    form.categories = values.filter((value) => !durationValues.has(value))
    form.durations = values.filter((value) => durationValues.has(value))
  },
})

const filterKeywords = computed({
  get: () => splitTags(form.blacklistTags),
  set: (values) => {
    form.blacklistTags = values.join(',')
  },
})

const includeKeywords = computed({
  get: () => splitTags(form.sourceTags),
  set: (values) => {
    form.sourceTags = values.join(',')
  },
})

function splitTags(value) {
  return String(value)
    .split(/[\s,，;；]+/)
    .map((item) => item.trim())
    .filter(Boolean)
}

function showToast(message) {
  toast.value = message

  if (toastTimer) {
    clearTimeout(toastTimer)
  }

  toastTimer = window.setTimeout(() => {
    toast.value = ''
  }, 2200)
}

function toggleSection(section) {
  openSections[section] = !openSections[section]
}

function validateAmount(value, allowDash = false) {
  const raw = String(value).trim()

  if (allowDash && raw === '-') {
    return ''
  }

  if (!raw) {
    return '请输入金额'
  }

  const number = Number(raw)
  if (!Number.isFinite(number)) {
    return '请输入数字'
  }

  if (number < 0) {
    return '金额不能小于 0'
  }

  return ''
}

function validatePercent(value) {
  const raw = String(value).trim()
  if (!raw) {
    return '请输入百分比'
  }

  const number = Number(raw)
  if (!Number.isFinite(number)) {
    return '请输入数字'
  }

  if (number < 0) {
    return '百分比不能小于 0'
  }

  return ''
}

function validateInteger(value) {
  const raw = String(value).trim()
  if (!raw) {
    return '请输入次数'
  }

  const number = Number(raw)
  if (!Number.isInteger(number)) {
    return '次数必须是整数'
  }

  if (number < 0) {
    return '次数不能小于 0'
  }

  return ''
}

function validatePrice(value, allowDash = false) {
  const raw = String(value).trim()

  if (allowDash && raw === '-') {
    return ''
  }

  if (!raw) {
    return '请输入价格'
  }

  const number = Number(raw)
  if (!Number.isFinite(number)) {
    return '请输入数字'
  }

  if (number < 0.001 || number > 0.999) {
    return '建议范围 0.001 到 0.999'
  }

  return ''
}

function addRangeError(next, minKey, maxKey, allowMaxDash = false) {
  const min = Number(String(form[minKey]).trim())
  const maxRaw = String(form[maxKey]).trim()
  if (allowMaxDash && maxRaw === '-') {
    return
  }
  const max = Number(maxRaw)
  if (Number.isFinite(min) && Number.isFinite(max) && max < min) {
    next[maxKey] = '最高值不能小于最低值'
  }
}

const errors = computed(() => {
  const next = {
    targetUser: validateAddress(form.targetUser),
    maxTotalSpend: validateAmount(form.maxTotalSpend),
    dailyOrderLimit: validateInteger(form.dailyOrderLimit),
    minuteOrderLimit: validateInteger(form.minuteOrderLimit),
    maxTokenSpend: validateAmount(form.maxTokenSpend),
    copyRatio: validatePercent(form.copyRatio),
    fixedAmount: validateAmount(form.fixedAmount),
    minBuyAmount: validateAmount(form.minBuyAmount),
    maxBuyAmount: validateAmount(form.maxBuyAmount, true),
    slippagePct: validatePercent(form.slippagePct),
    minSourceAmount: validateAmount(form.minSourceAmount),
    maxSourceAmount: validateAmount(form.maxSourceAmount, true),
    minBuyPrice: validatePrice(form.minBuyPrice),
    maxBuyPrice: validatePrice(form.maxBuyPrice, true),
    maxSlippagePct: validatePercent(form.maxSlippagePct),
    maxPriceDiff: validateAmount(form.maxPriceDiff),
    limitTimeoutSecs: validateInteger(form.limitTimeoutSecs),
    retryTimes: validateInteger(form.retryTimes),
    takeProfitPct: validatePercent(form.takeProfitPct),
    stopLossPct: validatePercent(form.stopLossPct),
    takeProfitSlippagePct: validatePercent(form.takeProfitSlippagePct),
    balanceTakeProfitUsd: validateAmount(form.balanceTakeProfitUsd),
    balanceStopLossUsd: validateAmount(form.balanceStopLossUsd),
    marketMaxExposure: validateAmount(form.marketMaxExposure),
    concurrentLimit: validateInteger(form.concurrentLimit),
  }

  addRangeError(next, 'minBuyAmount', 'maxBuyAmount', true)
  addRangeError(next, 'minSourceAmount', 'maxSourceAmount', true)
  addRangeError(next, 'minBuyPrice', 'maxBuyPrice', true)

  return next
})

const hasErrors = computed(() => Object.values(errors.value).some(Boolean))
const isDirty = computed(() => snapshotForm() !== savedSnapshot.value)

function validateAddress(value) {
  const raw = String(value).trim()
  if (!raw) {
    return '请输入跟单地址'
  }
  if (!/^0x[a-fA-F0-9]{40}$/.test(raw)) {
    return '请输入合法 0x 地址'
  }
  return ''
}

async function readJson(response) {
  const data = await response.json().catch(() => ({}))
  if (!response.ok) {
    throw new Error(data.error || '请求失败')
  }
  return data
}

async function loadBackendConfig() {
  try {
    const data = await readJson(await fetch('/api/config/simple'))
    if (data.config) {
      Object.assign(form, normalizeDraft(data.config))
      savedSnapshot.value = snapshotForm()
    }
    if (data.follow) {
      followStatus.value = data.follow
    }
  } catch {
    Object.assign(form, normalizeDraft(loadDraft(storageKey, defaultForm)))
    savedSnapshot.value = snapshotForm()
  }
}

function handleReset() {
  Object.assign(form, structuredClone(defaultForm))
  configName.value = '默认配置'
  clearDraft(storageKey)
  savedSnapshot.value = snapshotForm()
  showToast('已恢复默认参数')
}

const modal = reactive({
  open: false,
  title: '',
  description: '',
  inputValue: '',
  onConfirm: null,
})

const namedConfigs = ref([])

async function loadNamedConfigs() {
  try {
    const res = await fetch('/api/configs/named')
    const data = await res.json()
    namedConfigs.value = (data.configs || []).filter((c) => c.configType === 'simple' && (c.scope || 'profile') === 'profile')
  } catch (e) {
    // ignore
  }
}

async function handleSave() {
  if (hasErrors.value) {
    showToast('请先修正红色提示项')
    return
  }

  modal.title = '保存到配置'
  modal.description = '请输入此命名模板的名称（如：配置1、稳健型等）'
  modal.inputValue = `配置 ${namedConfigs.value.length + 1}`
  modal.onConfirm = async () => {
    isSubmitting.value = true
    try {
      await readJson(
        await fetch('/api/configs/named', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            name: modal.inputValue,
            configType: 'simple',
            scope: 'profile',
            configJson: buildConfigPayload(),
          }),
        }),
      )
      configName.value = modal.inputValue
      showToast('已保存到配置')
      loadNamedConfigs()
      modal.open = false
    } catch (error) {
      showToast(error.message || '保存失败')
    } finally {
      isSubmitting.value = false
    }
  }
  modal.open = true
}

function handleImportConfig(config) {
  Object.assign(form, normalizeDraft(config.configJson))
  configName.value = config.name
  showToast(`已导入配置: ${config.name}`)
}

async function handleSaveActiveConfig() {
  if (hasErrors.value) {
    showToast('请先修正红色提示项')
    return
  }

  isSubmitting.value = true
  try {
    const data = await readJson(
      await fetch('/api/config/simple', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(buildConfigPayload()),
      }),
    )
    saveDraft(storageKey, buildConfigPayload())
    savedSnapshot.value = snapshotForm()
    if (data.follow) {
      followStatus.value = data.follow
    }
    showToast('默认配置已保存')
  } catch (error) {
    showToast(error.message || '保存失败')
  } finally {
    isSubmitting.value = false
  }
}

async function handleSaveAddressConfig() {
  if (hasErrors.value) {
    showToast('请先修正红色提示项')
    return
  }

  isSubmitting.value = true
  try {
    await readJson(
      await fetch('/api/configs/named', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          name: `地址配置 ${form.targetUser.slice(0, 6)}...${form.targetUser.slice(-4)}`,
          configType: 'simple',
          scope: 'address',
          targetUser: form.targetUser,
          configJson: buildConfigPayload(),
        }),
      }),
    )
    showToast('已保存为该地址配置')
  } catch (error) {
    showToast(error.message || '保存失败')
  } finally {
    isSubmitting.value = false
  }
}

async function handleStart() {
  if (hasErrors.value) {
    showToast('请先修正红色提示项')
    return
  }

  isSubmitting.value = true
  try {
    const data = await readJson(
      await fetch('/api/config/simple/start', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(buildConfigPayload()),
      }),
    )
    savedSnapshot.value = snapshotForm()
    followStatus.value = data
    showToast('真实跟单已启动')
  } catch (error) {
    showToast(error.message || '启动跟单失败')
  } finally {
    isSubmitting.value = false
  }
}

async function handleStop() {
  isSubmitting.value = true
  try {
    await readJson(await fetch('/api/follow/stop', { method: 'POST' }))
    followStatus.value = { running: false, targetUser: null, startedAtLocal: null }
    showToast('跟单已停止')
  } catch (error) {
    showToast(error.message || '停止失败')
  } finally {
    isSubmitting.value = false
  }
}

onMounted(() => {
  loadBackendConfig()
  loadNamedConfigs()
})

onUnmounted(() => {
  if (toastTimer) {
    clearTimeout(toastTimer)
  }
})
</script>

<template>
  <SettingsPage
    :compact="compactMode"
  >
    <template #tabs>
      <nav class="module-subnav">
        <RouterLink to="/config/simple" class="module-subnav__item module-subnav__item--active">普通配置</RouterLink>
        <RouterLink to="/config/pro" class="module-subnav__item">
          PRO 配置
          <span class="tab-badge">PRO</span>
        </RouterLink>
      </nav>
    </template>

    <div class="settings-workspace settings-workspace--follow">
      <form class="settings-grid settings-grid--follow" @submit.prevent="handleSave">
        <div class="settings-column">
          <div class="settings-accordion-group">
            <section class="settings-accordion" :class="{ 'settings-accordion--open': openSections.target }">
              <button type="button" class="settings-accordion__header" @click="toggleSection('target')">
                <div>
                  <strong>跟单目标</strong>
                  <span>钱包地址和实时运行状态</span>
                </div>
                <i>{{ openSections.target ? '−' : '+' }}</i>
              </button>
              <div v-if="openSections.target" class="settings-accordion__body">
                <SettingsCard :compact="compactMode">
                  <div class="settings-config-toolbar">
                    <label class="settings-config-name">
                      <span>配置名称</span>
                      <input v-model="configName" type="text" placeholder="配置名称" />
                    </label>

                    <div class="settings-config-btns">
                      <div v-if="namedConfigs.length" class="settings-dropdown">
                        <button type="button" class="settings-action-btn">导入配置 ▼</button>
                        <div class="settings-dropdown-menu">
                          <button
                            v-for="c in namedConfigs"
                            :key="c.id"
                            type="button"
                            class="settings-dropdown-item"
                            @click="handleImportConfig(c)"
                          >
                            {{ c.name }}
                          </button>
                        </div>
                      </div>
                      <button type="button" class="settings-action-btn" @click="handleReset">重置默认参数</button>
                      <button type="button" class="settings-action-btn" @click="handleSave">保存到配置</button>
                      <button type="button" class="settings-action-btn" :disabled="hasErrors || isSubmitting" @click="handleSaveAddressConfig">
                        保存为该地址配置
                      </button>
                      <button
                        type="button"
                        class="settings-save-btn"
                        :class="{ 'settings-save-btn--dirty': isDirty && !hasErrors }"
                        :disabled="!isDirty || hasErrors || isSubmitting"
                        @click="handleSaveActiveConfig"
                      >
                        保存修改
                      </button>
                      <button
                        type="button"
                        class="settings-save-btn settings-save-btn--dirty"
                        :disabled="hasErrors || isSubmitting"
                        @click="handleStart"
                      >
                        {{ followStatus.running ? '重启并保存到任务' : '保存到任务并启动' }}
                      </button>
                    </div>
                  </div>

                  <div class="settings-row--inline">
                    <div class="settings-row__title">
                      <strong>目标钱包地址</strong>
                    </div>
                    <div class="settings-row__content">
                      <input v-model="form.targetUser" class="settings-input settings-input--address" type="text" placeholder="0x..." />
                      <p v-if="errors.targetUser" class="settings-error-text">{{ errors.targetUser }}</p>
                    </div>
                  </div>
                </SettingsCard>
              </div>
            </section>

            <section class="settings-accordion" :class="{ 'settings-accordion--open': openSections.amount }">
              <button type="button" class="settings-accordion__header" @click="toggleSection('amount')">
                <div>
                  <strong>买入设置</strong>
                  <span>金额模式、上下限和滑点保护</span>
                </div>
                <i>{{ openSections.amount ? '−' : '+' }}</i>
              </button>
              <div v-if="openSections.amount" class="settings-accordion__body">
                <SettingsCard title="跟单买入金额" :compact="compactMode">
                  <SettingsRow
                    title="按比例跟单"
                    description="开启后按目标地址买入金额的比例跟单；关闭后按固定金额。"
                    :compact="compactMode"
                  >
                    <label class="modern-switch" aria-label="按比例跟单">
                      <input v-model="isRatioMode" type="checkbox" />
                      <span></span>
                    </label>
                  </SettingsRow>

                  <SettingsRow
                    v-if="form.ratioMode"
                    title="跟单比例"
                    description="例如 50% 表示目标买入 100 USD 时，本账户买入 50 USD。"
                    :compact="compactMode"
                    :error="errors.copyRatio"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.copyRatio" class="settings-input" type="text" inputmode="decimal" />
                      <span>%</span>
                    </div>
                  </SettingsRow>

                  <SettingsRow
                    v-else
                    title="固定买入金额"
                    description="关闭比例跟单时，每次按该金额买入。"
                    :compact="compactMode"
                    :error="errors.fixedAmount"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.fixedAmount" class="settings-input" type="text" inputmode="decimal" />
                      <span>USD</span>
                    </div>
                  </SettingsRow>

                  <SettingsRow
                    title="最低买入金额"
                    description="低于该金额时按最低金额执行。"
                    :compact="compactMode"
                    :error="errors.minBuyAmount"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.minBuyAmount" class="settings-input" type="text" inputmode="decimal" />
                      <span>USD</span>
                    </div>
                  </SettingsRow>

                  <SettingsRow
                    title="最高买入金额"
                    description="填写 - 表示不限制。"
                    :compact="compactMode"
                    :error="errors.maxBuyAmount"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.maxBuyAmount" class="settings-input" type="text" inputmode="decimal" />
                      <span>USD</span>
                    </div>
                  </SettingsRow>

                  <SettingsRow
                    title="滑点保护"
                    description="用于计算最差可接受成交价，0 表示不额外放宽价格。"
                    :compact="compactMode"
                    :error="errors.slippagePct"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.slippagePct" class="settings-input" type="text" inputmode="decimal" />
                      <span>%</span>
                    </div>
                  </SettingsRow>
                </SettingsCard>
              </div>
            </section>

            <section class="settings-accordion" :class="{ 'settings-accordion--open': openSections.sourceRange }">
              <button type="button" class="settings-accordion__header" @click="toggleSection('sourceRange')">
                <div>
                  <strong>买入范围</strong>
                  <span>按目标订单金额和价格过滤</span>
                </div>
                <i>{{ openSections.sourceRange ? '−' : '+' }}</i>
              </button>
              <div v-if="openSections.sourceRange" class="settings-accordion__body">
                <SettingsCard title="跟单买入金额价格范围设置" :compact="compactMode">
                  <SettingsRow title="最低限额买入" description="开启后只跟随满足金额和价格范围的买入订单。" :compact="compactMode">
                    <label class="modern-switch" aria-label="最低限额买入">
                      <input v-model="form.sourceRangeEnabled" type="checkbox" />
                      <span></span>
                    </label>
                  </SettingsRow>

                  <SettingsRow
                    v-if="form.sourceRangeEnabled"
                    title="金额最低"
                    description="目标地址买入金额低于该值时不跟单。"
                    :compact="compactMode"
                    :error="errors.minSourceAmount"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.minSourceAmount" class="settings-input" type="text" inputmode="decimal" />
                      <span>USD</span>
                    </div>
                  </SettingsRow>

                  <SettingsRow
                    v-if="form.sourceRangeEnabled"
                    title="金额最高"
                    description="目标地址买入金额高于该值时不跟单，填写 - 表示不限制。"
                    :compact="compactMode"
                    :error="errors.maxSourceAmount"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.maxSourceAmount" class="settings-input" type="text" inputmode="decimal" />
                      <span>USD</span>
                    </div>
                  </SettingsRow>

                  <SettingsRow
                    v-if="form.sourceRangeEnabled"
                    title="价格最低"
                    description="目标地址买入价格低于该值时不跟单。"
                    :compact="compactMode"
                    :error="errors.minBuyPrice"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.minBuyPrice" class="settings-input" type="text" inputmode="decimal" />
                      <span>USD</span>
                    </div>
                  </SettingsRow>

                  <SettingsRow
                    v-if="form.sourceRangeEnabled"
                    title="价格最高"
                    description="目标地址买入价格高于该值时不跟单，填写 - 表示不限制。"
                    :compact="compactMode"
                    :error="errors.maxBuyPrice"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.maxBuyPrice" class="settings-input" type="text" inputmode="decimal" />
                      <span>USD</span>
                    </div>
                  </SettingsRow>
                </SettingsCard>
              </div>
            </section>
          </div>
        </div>

        <div class="settings-column">
          <div class="settings-accordion-group">
            <section class="settings-accordion" :class="{ 'settings-accordion--open': openSections.tpSl }">
              <button type="button" class="settings-accordion__header" @click="toggleSection('tpSl')">
                <div>
                  <strong>止盈 / 止损</strong>
                  <span>自动卖出触发条件</span>
                </div>
                <i>{{ openSections.tpSl ? '−' : '+' }}</i>
              </button>
              <div v-if="openSections.tpSl" class="settings-accordion__body">
                <SettingsCard title="止盈 / 止损" :compact="compactMode">
                  <SettingsRow title="启用止盈止损" description="达到条件后自动卖出。" :compact="compactMode">
                    <label class="modern-switch" aria-label="启用止盈止损">
                      <input v-model="tpSlEnabled" type="checkbox" />
                      <span></span>
                    </label>
                  </SettingsRow>

                  <SettingsRow v-if="tpSlEnabled" title="按百分比 / 固定金额" description="选择止盈止损的计算方式。" :compact="compactMode">
                    <select v-model="tpSlCalcMode" class="settings-input">
                      <option v-for="option in tpSlModeOptions" :key="option.value" :value="option.value">
                        {{ option.label }}
                      </option>
                    </select>
                  </SettingsRow>

                  <SettingsRow
                    v-if="tpSlEnabled"
                    title="止盈比例"
                    description="价格相对买入价上涨到该比例时卖出。"
                    :compact="compactMode"
                    :error="errors.takeProfitPct"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.takeProfitPct" class="settings-input" type="text" inputmode="decimal" />
                      <span>%</span>
                    </div>
                  </SettingsRow>

                  <SettingsRow
                    v-if="tpSlEnabled"
                    title="止损比例"
                    description="价格相对买入价下跌到该比例时卖出。"
                    :compact="compactMode"
                    :error="errors.stopLossPct"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.stopLossPct" class="settings-input" type="text" inputmode="decimal" />
                      <span>%</span>
                    </div>
                  </SettingsRow>

                  <SettingsRow
                    v-if="tpSlEnabled"
                    title="止盈滑点"
                    description="止盈触发后的卖出滑点限制。"
                    :compact="compactMode"
                    :error="errors.takeProfitSlippagePct"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.takeProfitSlippagePct" class="settings-input" type="text" inputmode="decimal" />
                      <span>%</span>
                    </div>
                  </SettingsRow>
                </SettingsCard>
              </div>
            </section>

            <section class="settings-accordion" :class="{ 'settings-accordion--open': openSections.sell }">
              <button type="button" class="settings-accordion__header" @click="toggleSection('sell')">
                <div>
                  <strong>卖出设置</strong>
                  <span>卖出方式、限价等待和重试</span>
                </div>
                <i>{{ openSections.sell ? '−' : '+' }}</i>
              </button>
              <div v-if="openSections.sell" class="settings-accordion__body">
                <SettingsCard title="跟单卖出设置" :compact="compactMode">
                  <SettingsRow title="市价单 / 限价单" description="卖出跟单时使用市价或限价方式。" :compact="compactMode">
                    <select v-model="form.sellOrderMode" class="settings-input">
                      <option v-for="option in sellOrderOptions" :key="option.value" :value="option.value">
                        {{ option.label }}
                      </option>
                    </select>
                  </SettingsRow>

                  <SettingsRow
                    v-if="form.sellOrderMode === 'market'"
                    title="卖出滑点"
                    description="市价单允许的最大滑点。"
                    :compact="compactMode"
                    :error="errors.maxSlippagePct"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.maxSlippagePct" class="settings-input" type="text" inputmode="decimal" />
                      <span>%</span>
                    </div>
                  </SettingsRow>

                  <SettingsRow
                    v-if="form.sellOrderMode === 'limit'"
                    title="限价价差"
                    description="按目标价格允许的最大限价差。"
                    :compact="compactMode"
                    :error="errors.maxPriceDiff"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.maxPriceDiff" class="settings-input" type="text" inputmode="decimal" />
                      <span>USD</span>
                    </div>
                  </SettingsRow>

                  <SettingsRow
                    v-if="form.sellOrderMode === 'limit'"
                    title="限价等待时间"
                    description="超过该秒数未成交则按重试规则处理。"
                    :compact="compactMode"
                    :error="errors.limitTimeoutSecs"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.limitTimeoutSecs" class="settings-input" type="text" inputmode="numeric" />
                      <span>秒</span>
                    </div>
                  </SettingsRow>

                  <SettingsRow
                    v-if="form.sellOrderMode === 'limit'"
                    title="失败重试次数"
                    description="限价卖出失败后的重试次数。"
                    :compact="compactMode"
                    :error="errors.retryTimes"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.retryTimes" class="settings-input" type="text" inputmode="numeric" />
                      <span>次</span>
                    </div>
                  </SettingsRow>
                </SettingsCard>
              </div>
            </section>

            <section class="settings-accordion" :class="{ 'settings-accordion--open': openSections.behavior }">
              <button type="button" class="settings-accordion__header" @click="toggleSection('behavior')">
                <div>
                  <strong>跟单行为</strong>
                  <span>方向和买卖开关</span>
                </div>
                <i>{{ openSections.behavior ? '−' : '+' }}</i>
              </button>
              <div v-if="openSections.behavior" class="settings-accordion__body">
                <SettingsCard title="跟单行为" :compact="compactMode">
                  <SettingsRow title="正向跟单" description="开启后按目标地址相同方向跟单。" :compact="compactMode">
                    <label class="modern-switch" aria-label="正向跟单">
                      <input v-model="isForward" type="checkbox" />
                      <span></span>
                    </label>
                  </SettingsRow>

                  <SettingsRow title="买入跟单" description="目标地址买入时，系统自动跟随买入。" :compact="compactMode">
                    <label class="modern-switch" aria-label="买入跟单">
                      <input v-model="form.followBuy" type="checkbox" />
                      <span></span>
                    </label>
                  </SettingsRow>

                  <SettingsRow title="卖出跟单" description="目标地址卖出时，系统自动跟随卖出。" :compact="compactMode">
                    <label class="modern-switch" aria-label="卖出跟单">
                      <input v-model="form.followSell" type="checkbox" />
                      <span></span>
                    </label>
                  </SettingsRow>
                </SettingsCard>
              </div>
            </section>

            <section class="settings-accordion" :class="{ 'settings-accordion--open': openSections.risk }">
              <button type="button" class="settings-accordion__header" @click="toggleSection('risk')">
                <div>
                  <strong>风险上限</strong>
                  <span>仓位和单代币花费限制</span>
                </div>
                <i>{{ openSections.risk ? '−' : '+' }}</i>
              </button>
              <div v-if="openSections.risk" class="settings-accordion__body">
                <SettingsCard title="风险上限" :compact="compactMode">
                  <SettingsRow
                    title="持仓最大总花费"
                    description="超过该金额后停止继续买入，卖出或结算后恢复。"
                    :compact="compactMode"
                    :error="errors.maxTotalSpend"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.maxTotalSpend" class="settings-input" type="text" inputmode="decimal" />
                      <span>USD</span>
                    </div>
                  </SettingsRow>

                  <SettingsRow
                    title="单代币最大花费"
                    description="单个 Yes 或 No 代币的最大买入总金额。"
                    :compact="compactMode"
                    :error="errors.maxTokenSpend"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.maxTokenSpend" class="settings-input" type="text" inputmode="decimal" />
                      <span>USD</span>
                    </div>
                  </SettingsRow>

                  <SettingsRow title="订单类型" description="FOK 表示无法全部成交时取消本次跟单。" :compact="compactMode">
                    <select v-model="form.orderType" class="settings-input">
                      <option v-for="option in orderTypeOptions" :key="option.value" :value="option.value">
                        {{ option.label }}
                      </option>
                    </select>
                  </SettingsRow>
                </SettingsCard>
              </div>
            </section>

            <section class="settings-accordion" :class="{ 'settings-accordion--open': openSections.frequency }">
              <button type="button" class="settings-accordion__header" @click="toggleSection('frequency')">
                <div>
                  <strong>频率限制</strong>
                  <span>跟单次数和分钟级冷却控制</span>
                </div>
                <i>{{ openSections.frequency ? '−' : '+' }}</i>
              </button>
              <div v-if="openSections.frequency" class="settings-accordion__body">
                <SettingsCard title="频率限制" :compact="compactMode">
                  <SettingsRow
                    title="单日跟单次数"
                    description="每个跟单地址在 UTC 24 小时内最多跟单次数。"
                    :compact="compactMode"
                    :error="errors.dailyOrderLimit"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.dailyOrderLimit" class="settings-input" type="text" inputmode="numeric" />
                      <span>次</span>
                    </div>
                  </SettingsRow>

                  <SettingsRow
                    title="跟单冷却时间"
                    description="1 分钟内如果发生多笔交易，最多跟单指定次数。"
                    :compact="compactMode"
                    :error="errors.minuteOrderLimit"
                  >
                    <div class="control-with-unit control-with-unit--wide">
                      <input v-model="form.minuteOrderLimit" class="settings-input" type="text" inputmode="numeric" />
                      <span>次 / 分钟</span>
                    </div>
                  </SettingsRow>
                </SettingsCard>
              </div>
            </section>

            <section class="settings-accordion" :class="{ 'settings-accordion--open': openSections.balance }">
              <button type="button" class="settings-accordion__header" @click="toggleSection('balance')">
                <div>
                  <strong>余额止盈 / 止损</strong>
                  <span>账户层面的盈亏保护</span>
                </div>
                <i>{{ openSections.balance ? '−' : '+' }}</i>
              </button>
              <div v-if="openSections.balance" class="settings-accordion__body">
                <SettingsCard title="余额止盈 / 止损" :compact="compactMode">
                  <SettingsRow
                    title="余额止盈"
                    description="账户浮盈达到该金额后停止或卖出。"
                    :compact="compactMode"
                    :error="errors.balanceTakeProfitUsd"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.balanceTakeProfitUsd" class="settings-input" type="text" inputmode="decimal" />
                      <span>USD</span>
                    </div>
                  </SettingsRow>

                  <SettingsRow
                    title="余额止损"
                    description="账户浮亏达到该金额后停止或卖出。"
                    :compact="compactMode"
                    :error="errors.balanceStopLossUsd"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.balanceStopLossUsd" class="settings-input" type="text" inputmode="decimal" />
                      <span>USD</span>
                    </div>
                  </SettingsRow>
                </SettingsCard>
              </div>
            </section>

            <section class="settings-accordion" :class="{ 'settings-accordion--open': openSections.market }">
              <button type="button" class="settings-accordion__header" @click="toggleSection('market')">
                <div>
                  <strong>市场配置</strong>
                  <span>市场花费、数量和类型限制</span>
                </div>
                <i>{{ openSections.market ? '−' : '+' }}</i>
              </button>
              <div v-if="openSections.market" class="settings-accordion__body">
                <SettingsCard title="市场配置" :compact="compactMode">
                  <SettingsRow
                    title="单市场最大花费"
                    description="单个市场中 Yes 或 No 的最大买入总金额。"
                    :compact="compactMode"
                    :error="errors.marketMaxExposure"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.marketMaxExposure" class="settings-input" type="text" inputmode="decimal" />
                      <span>USD</span>
                    </div>
                  </SettingsRow>

                  <SettingsRow
                    title="做大市场数"
                    description="同一时间最多允许参与的市场数量。"
                    :compact="compactMode"
                    :error="errors.concurrentLimit"
                  >
                    <div class="control-with-unit">
                      <input v-model="form.concurrentLimit" class="settings-input" type="text" inputmode="numeric" />
                      <span>个</span>
                    </div>
                  </SettingsRow>

                  <SettingsRow title="指定市场类型" description="只跟单指定类型的市场。" :compact="compactMode">
                    <TagSelector v-model="marketTags" :options="marketTagOptions" />
                  </SettingsRow>
                </SettingsCard>
              </div>
            </section>

            <section class="settings-accordion" :class="{ 'settings-accordion--open': openSections.keywords }">
              <button type="button" class="settings-accordion__header" @click="toggleSection('keywords')">
                <div>
                  <strong>关键词设置</strong>
                  <span>过滤或限定市场关键词</span>
                </div>
                <i>{{ openSections.keywords ? '−' : '+' }}</i>
              </button>
              <div v-if="openSections.keywords" class="settings-accordion__body">
                <SettingsCard title="关键词设置" :compact="compactMode">
                  <SettingsRow title="过滤关键词" description="目标市场命中这些词时不跟单。" :compact="compactMode">
                    <button type="button" class="keyword-config-btn" @click="keywordModal = 'filter'">
                      设置
                      <span>{{ filterKeywords.length }}</span>
                    </button>
                  </SettingsRow>

                  <SettingsRow title="包含关键词" description="目标市场命中这些词时才允许跟单。" :compact="compactMode">
                    <button type="button" class="keyword-config-btn" @click="keywordModal = 'include'">
                      设置
                      <span>{{ includeKeywords.length }}</span>
                    </button>
                  </SettingsRow>
                </SettingsCard>
              </div>
            </section>
          </div>
        </div>
      </form>
    </div>

    <KeywordModal
      v-model="filterKeywords"
      :open="keywordModal === 'filter'"
      title="过滤关键词"
      description="目标市场命中这些词时不跟单。"
      @close="keywordModal = ''"
      @confirm="keywordModal = ''"
    />
    <KeywordModal
      v-model="includeKeywords"
      :open="keywordModal === 'include'"
      title="包含关键词"
      description="目标市场命中这些词时才允许跟单。"
      @close="keywordModal = ''"
      @confirm="keywordModal = ''"
    />

    <ConfirmModal
      :open="modal.open"
      :title="modal.title"
      :description="modal.description"
      v-model:input-value="modal.inputValue"
      show-input
      @close="modal.open = false"
      @confirm="modal.onConfirm"
    />

    <transition name="toast-fade">
      <div v-if="toast" class="settings-toast">{{ toast }}</div>
    </transition>
  </SettingsPage>
</template>
