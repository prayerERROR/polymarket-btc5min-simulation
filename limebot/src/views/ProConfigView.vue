<!-- PRO 高级配置页，管理高级风控、卖出、止盈止损和过滤参数。 -->
<script setup>
import { computed, onMounted, onUnmounted, reactive, ref } from 'vue'
import { RouterLink } from 'vue-router'
import ConfirmModal from '../components/ConfirmModal.vue'
import KeywordModal from '../components/KeywordModal.vue'
import NumberInputWithUnit from '../components/NumberInputWithUnit.vue'
import SegmentedControl from '../components/SegmentedControl.vue'
import SettingsCard from '../components/SettingsCard.vue'
import SettingsPage from '../components/SettingsPage.vue'
import SettingsRow from '../components/SettingsRow.vue'
import SettingsSection from '../components/SettingsSection.vue'
import Switch from '../components/Switch.vue'
import TagSelector from '../components/TagSelector.vue'
import { clearDraft, loadDraft, saveDraft } from '../utils/formStorage'

const storageKey = 'limebot-pro-config'

const defaultForm = {
  strategyName: 'ETH 15m Pro',
  walletLabel: 'W2',
  targetWallet: '',
  status: 'running',
  direction: 'forward',
  followBuy: true,
  followSell: true,
  amountMode: 'ratio',
  amountUnit: 'usdc',
  fixedAmount: '25',
  copyRatio: '35',
  minOrderAmount: '5',
  maxOrderAmount: '80',
  accountMaxExposure: '1500',
  addressMaxExposure: '400',
  marketMaxExposure: '180',
  outcomeMaxExposure: '90',
  orderType: 'fok-limit',
  maxPriceDiff: '0.02',
  maxSlippagePct: '4',
  limitTimeoutSecs: '8',
  retryMode: 'skip',
  retryTimes: '0',
  cooldownSecs: '10',
  dailyOrderLimit: '80',
  minuteOrderLimit: '6',
  concurrentLimit: '3',
  autoSellMode: 'follow-source',
  takeProfitPct: '25',
  stopLossPct: '12',
  trailingStopPct: '8',
  minBuyPrice: '0.15',
  maxBuyPrice: '0.85',
  minTimeRemainingSecs: '90',
  maxTimeRemainingSecs: '3600',
  minSourceAmount: '20',
  minLiquidityUsd: '1200',
  tagMode: 'whitelist-first',
  categories: ['Crypto', 'ETH'],
  durations: ['15m', '1h'],
  sourceTags: 'smart-money,eth-core',
  blacklistTags: 'lottery,illiquid',
  notes: '',
  sourceRangeEnabled: true,
  maxSourceAmount: '-',
  sellOrderMode: 'market',
  tpSlCalcMode: 'percent',
  takeProfitSlippagePct: '30',
  balanceTakeProfitUsd: '300',
  balanceStopLossUsd: '50',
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
const savedSnapshot = ref(JSON.stringify(defaultForm))
const toast = ref('')
const resetArmed = ref(false)
const keywordModal = ref('')
const followStatus = ref({ running: false, targetUser: null, startedAtLocal: null })
const isSubmitting = ref(false)

let countdownTimer
let toastTimer
let resetTimer

const isForward = computed({
  get: () => form.direction === 'forward',
  set: (value) => {
    form.direction = value ? 'forward' : 'reverse'
  },
})

const isRatioMode = computed({
  get: () => form.amountMode === 'ratio',
  set: (value) => {
    form.amountMode = value ? 'ratio' : 'fixed'
  },
})

const tpSlEnabled = computed({
  get: () => ['tp-sl', 'trailing'].includes(form.autoSellMode),
  set: (value) => {
    form.autoSellMode = value ? 'tp-sl' : 'follow-source'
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

function snapshotForm() {
  return JSON.stringify({ ...form })
}

function normalizeDraft(draft) {
  const normalized = structuredClone(defaultForm)
  Object.keys(defaultForm).forEach((key) => {
    if (Object.prototype.hasOwnProperty.call(draft, key)) {
      normalized[key] = draft[key]
    }
  })
  return normalized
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

function asNumber(value, allowDash = false) {
  const raw = String(value).trim()
  if (allowDash && raw === '-') {
    return null
  }
  if (!raw) {
    return Number.NaN
  }
  return Number(raw)
}

function validateAmount(value, allowDash = false) {
  const number = asNumber(value, allowDash)
  if (number === null) {
    return ''
  }
  if (!Number.isFinite(number)) {
    return '请输入数字'
  }
  if (number < 0) {
    return '金额不能小于 0'
  }
  return ''
}

function validatePercent(value) {
  const number = asNumber(value)
  if (!Number.isFinite(number)) {
    return '请输入数字'
  }
  if (number < 0) {
    return '百分比不能小于 0'
  }
  return ''
}

function validateInteger(value, allowDash = false) {
  const number = asNumber(value, allowDash)
  if (number === null) {
    return ''
  }
  if (!Number.isInteger(number)) {
    return '次数必须为整数'
  }
  if (number < 0) {
    return '次数不能小于 0'
  }
  return ''
}

function validatePrice(value, allowDash = false) {
  const number = asNumber(value, allowDash)
  if (number === null) {
    return ''
  }
  if (!Number.isFinite(number)) {
    return '请输入价格'
  }
  if (number < 0.001 || number > 0.999) {
    return '建议范围 0.001 到 0.999'
  }
  return ''
}

function validateAddress(value, required = false) {
  const raw = String(value).trim()
  if (!raw) {
    return required ? '请输入目标钱包地址' : ''
  }
  if (!/^0x[a-fA-F0-9]{40}$/.test(raw)) {
    return '请输入合法 0x 地址'
  }
  return ''
}

function validateRange(errors, minKey, maxKey, options = {}) {
  const min = asNumber(form[minKey], options.allowMinDash)
  const max = asNumber(form[maxKey], options.allowMaxDash)

  if (min === null || max === null || !Number.isFinite(min) || !Number.isFinite(max)) {
    return
  }

  if (max < min) {
    errors[maxKey] = '最高值不能小于最低值'
  }
}

const errors = computed(() => {
  const next = {
    targetWallet: validateAddress(form.targetWallet),
    accountMaxExposure: validateAmount(form.accountMaxExposure),
    dailyOrderLimit: validateInteger(form.dailyOrderLimit),
    minuteOrderLimit: validateInteger(form.minuteOrderLimit),
    outcomeMaxExposure: validateAmount(form.outcomeMaxExposure),
    copyRatio: validatePercent(form.copyRatio),
    fixedAmount: validateAmount(form.fixedAmount),
    minOrderAmount: validateAmount(form.minOrderAmount),
    maxOrderAmount: validateAmount(form.maxOrderAmount, true),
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
    concurrentLimit: validateInteger(form.concurrentLimit, true),
  }

  validateRange(next, 'minOrderAmount', 'maxOrderAmount', { allowMaxDash: true })
  validateRange(next, 'minSourceAmount', 'maxSourceAmount', { allowMaxDash: true })
  validateRange(next, 'minBuyPrice', 'maxBuyPrice', { allowMaxDash: true })

  return next
})

const hasErrors = computed(() => Object.values(errors.value).some(Boolean))
const isDirty = computed(() => snapshotForm() !== savedSnapshot.value)

async function readJson(response) {
  const data = await response.json().catch(() => ({}))
  if (!response.ok) {
    throw new Error(data.error || '请求失败')
  }
  return data
}

async function loadBackendConfig() {
  try {
    const data = await readJson(await fetch('/api/config/pro'))
    if (data.config) {
      Object.assign(form, normalizeDraft(data.config))
      savedSnapshot.value = snapshotForm()
      saveDraft(storageKey, { ...form })
    } else {
      Object.assign(form, normalizeDraft(loadDraft(storageKey, defaultForm)))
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
    namedConfigs.value = (data.configs || []).filter((c) => c.configType === 'pro' && (c.scope || 'profile') === 'profile')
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
            configType: 'pro',
            scope: 'profile',
            configJson: { ...form },
          }),
        }),
      )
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
      await fetch('/api/config/pro', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ ...form }),
      }),
    )
    saveDraft(storageKey, { ...form })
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

  const targetWallet = form.targetWallet.trim()
  isSubmitting.value = true
  try {
    await readJson(
      await fetch('/api/configs/named', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          name: `地址 PRO 配置 ${targetWallet.slice(0, 6)}...${targetWallet.slice(-4)}`,
          configType: 'pro',
          scope: 'address',
          targetUser: targetWallet,
          configJson: { ...form },
        }),
      }),
    )
    showToast('已保存为该地址 PRO 配置')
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
      await fetch('/api/config/pro/start', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ ...form }),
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

function handleReset() {
  if (!resetArmed.value) {
    resetArmed.value = true
    showToast('再次点击重置默认参数确认')

    if (resetTimer) {
      clearTimeout(resetTimer)
    }

    resetTimer = window.setTimeout(() => {
      resetArmed.value = false
    }, 3600)
    return
  }

  Object.assign(form, structuredClone(defaultForm))
  clearDraft(storageKey)
  savedSnapshot.value = snapshotForm()
  resetArmed.value = false
  showToast('已恢复默认参数')
}

function closeKeywordModal() {
  keywordModal.value = ''
}

onMounted(() => {
  loadBackendConfig()
  loadNamedConfigs()
})

onUnmounted(() => {
  if (countdownTimer) {
    clearInterval(countdownTimer)
  }
  if (toastTimer) {
    clearTimeout(toastTimer)
  }
  if (resetTimer) {
    clearTimeout(resetTimer)
  }
})
</script>

<template>
  <SettingsPage
    :compact="compactMode"
  >
    <template #tabs>
      <nav class="module-subnav">
        <RouterLink to="/config/simple" class="module-subnav__item">普通配置</RouterLink>
        <RouterLink to="/config/pro" class="module-subnav__item module-subnav__item--active">
          PRO 配置
          <span class="tab-badge">PRO</span>
        </RouterLink>
      </nav>
    </template>

    <SettingsSection>
      <div class="settings-column">
        <SettingsCard label="PRO 目标和运行">
          <div class="settings-config-toolbar">
            <label class="settings-config-name">
              <span>配置名称</span>
              <input v-model="form.strategyName" type="text" placeholder="配置名称" />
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
              <input v-model="form.targetWallet" class="settings-input settings-input--address" type="text" placeholder="0x..." />
              <p v-if="errors.targetWallet" class="settings-error-text">{{ errors.targetWallet }}</p>
            </div>
          </div>
        </SettingsCard>

        <SettingsCard label="方向" :compact="compactMode">
          <SettingsRow label="正向跟单" description="开启后按目标地址相同方向跟单。" :compact="compactMode">
            <Switch v-model="isForward" aria-label="正向跟单" />
          </SettingsRow>
        </SettingsCard>

        <SettingsCard label="跟单买卖" :compact="compactMode">
          <SettingsRow label="买入跟单" description="目标地址买入时自动跟随买入。" :compact="compactMode">
            <Switch v-model="form.followBuy" aria-label="买入跟单" />
          </SettingsRow>
          <SettingsRow label="卖出跟单" description="目标地址卖出时自动跟随卖出。" :compact="compactMode">
            <Switch v-model="form.followSell" aria-label="卖出跟单" />
          </SettingsRow>
        </SettingsCard>

        <SettingsCard label="买入参数配置" :compact="compactMode">
          <SettingsRow
            label="持仓最大总花费"
            description="超过该金额后停止买入，卖出或结算后恢复。"
            :compact="compactMode"
            :error="errors.accountMaxExposure"
          >
            <NumberInputWithUnit v-model="form.accountMaxExposure" unit="USD" />
          </SettingsRow>
          <SettingsRow
            label="单日跟单次数"
            description="每个跟单地址在 UTC 24 小时内最多跟单次数。"
            :compact="compactMode"
            :error="errors.dailyOrderLimit"
          >
            <NumberInputWithUnit v-model="form.dailyOrderLimit" unit="次" inputmode="numeric" />
          </SettingsRow>
          <SettingsRow
            label="跟单冷却时间"
            description="1 分钟内如果发生多笔交易，最多跟单指定次数。"
            :compact="compactMode"
            :error="errors.minuteOrderLimit"
          >
            <NumberInputWithUnit v-model="form.minuteOrderLimit" unit="次 / 分钟" inputmode="numeric" />
          </SettingsRow>
          <SettingsRow
            label="单代币最大花费"
            description="单个 Yes 或 No 代币的最大买入总金额。"
            :compact="compactMode"
            :error="errors.outcomeMaxExposure"
          >
            <NumberInputWithUnit v-model="form.outcomeMaxExposure" unit="USD" />
          </SettingsRow>
          <SettingsRow label="订单类型" description="FOK 表示无法全部成交时取消本次跟单。" :compact="compactMode">
            <SegmentedControl v-model="form.orderType" :options="orderTypeOptions" />
          </SettingsRow>
        </SettingsCard>

        <SettingsCard label="跟单买入金额" :compact="compactMode">
          <SettingsRow
            label="按比例跟单"
            description="开启后按目标地址买入金额比例跟单，关闭后使用固定金额。"
            :compact="compactMode"
          >
            <Switch v-model="isRatioMode" aria-label="按比例跟单" />
          </SettingsRow>
          <SettingsRow
            v-if="isRatioMode"
            label="跟单比例"
            description="开启比例跟单时按该比例计算买入金额。"
            :compact="compactMode"
            :error="errors.copyRatio"
          >
            <NumberInputWithUnit v-model="form.copyRatio" unit="%" />
          </SettingsRow>
          <SettingsRow
            v-else
            label="固定金额"
            description="关闭比例跟单时使用该金额。"
            :compact="compactMode"
            :error="errors.fixedAmount"
          >
            <NumberInputWithUnit v-model="form.fixedAmount" unit="USD" />
          </SettingsRow>
          <SettingsRow
            label="最低买入金额"
            description="低于该金额时按最低金额执行。"
            :compact="compactMode"
            :error="errors.minOrderAmount"
          >
            <NumberInputWithUnit v-model="form.minOrderAmount" unit="USD" />
          </SettingsRow>
          <SettingsRow
            label="最高买入金额"
            description="填写 - 表示不限制。"
            :compact="compactMode"
            :error="errors.maxOrderAmount"
          >
            <NumberInputWithUnit v-model="form.maxOrderAmount" unit="USD" />
          </SettingsRow>
        </SettingsCard>

        <SettingsCard label="跟单买入金额价格范围设置" :compact="compactMode">
          <SettingsRow
            label="最低限额买入"
            description="开启后，只有目标地址买入金额达到最低要求才跟单。"
            :compact="compactMode"
          >
            <Switch v-model="form.sourceRangeEnabled" aria-label="最低限额买入" />
          </SettingsRow>
          <SettingsRow
            v-if="form.sourceRangeEnabled"
            label="金额最低"
            description="目标地址买入金额低于该值时不跟单。"
            :compact="compactMode"
            :error="errors.minSourceAmount"
          >
            <NumberInputWithUnit v-model="form.minSourceAmount" unit="USD" />
          </SettingsRow>
          <SettingsRow
            v-if="form.sourceRangeEnabled"
            label="金额最高"
            description="目标地址买入金额高于该值时不跟单。"
            :compact="compactMode"
            :error="errors.maxSourceAmount"
          >
            <NumberInputWithUnit v-model="form.maxSourceAmount" unit="USD" />
          </SettingsRow>
          <SettingsRow
            v-if="form.sourceRangeEnabled"
            label="价格最低"
            description="目标地址买入价格低于该值时不跟单。"
            :compact="compactMode"
            :error="errors.minBuyPrice"
          >
            <NumberInputWithUnit v-model="form.minBuyPrice" unit="USD" />
          </SettingsRow>
          <SettingsRow
            v-if="form.sourceRangeEnabled"
            label="价格最高"
            description="目标地址买入价格高于该值时不跟单。"
            :compact="compactMode"
            :error="errors.maxBuyPrice"
          >
            <NumberInputWithUnit v-model="form.maxBuyPrice" unit="USD" />
          </SettingsRow>
        </SettingsCard>
      </div>

      <div class="settings-column">
        <SettingsCard label="跟单卖出设置" :compact="compactMode">
          <SettingsRow label="市价单 / 限价单" description="卖出跟单时使用市价或限价方式。" :compact="compactMode">
            <SegmentedControl v-model="form.sellOrderMode" :options="sellOrderOptions" />
          </SettingsRow>
          <SettingsRow
            v-if="form.sellOrderMode === 'market'"
            label="卖出滑点"
            description="市价单允许的最大滑点。"
            :compact="compactMode"
            :error="errors.maxSlippagePct"
          >
            <NumberInputWithUnit v-model="form.maxSlippagePct" unit="%" />
          </SettingsRow>
          <SettingsRow
            v-if="form.sellOrderMode === 'limit'"
            label="限价价差"
            description="按目标价格允许的最大限价差。"
            :compact="compactMode"
            :error="errors.maxPriceDiff"
          >
            <NumberInputWithUnit v-model="form.maxPriceDiff" unit="USD" />
          </SettingsRow>
          <SettingsRow
            v-if="form.sellOrderMode === 'limit'"
            label="限价等待时间"
            description="超过该秒数未成交则按重试规则处理。"
            :compact="compactMode"
            :error="errors.limitTimeoutSecs"
          >
            <NumberInputWithUnit v-model="form.limitTimeoutSecs" unit="秒" inputmode="numeric" />
          </SettingsRow>
          <SettingsRow
            v-if="form.sellOrderMode === 'limit'"
            label="失败重试次数"
            description="限价卖出失败后的重试次数。"
            :compact="compactMode"
            :error="errors.retryTimes"
          >
            <NumberInputWithUnit v-model="form.retryTimes" unit="次" inputmode="numeric" />
          </SettingsRow>
        </SettingsCard>

        <SettingsCard label="止盈 / 止损" :compact="compactMode">
          <SettingsRow
            label="启用止盈止损"
            description="买入后系统自动监控价格，达到条件后自动卖出。"
            :compact="compactMode"
          >
            <Switch v-model="tpSlEnabled" aria-label="启用止盈止损" />
          </SettingsRow>
          <SettingsRow v-if="tpSlEnabled" label="按百分比 / 固定金额" description="选择止盈止损的计算方式。" :compact="compactMode">
            <SegmentedControl v-model="form.tpSlCalcMode" :options="tpSlModeOptions" />
          </SettingsRow>
          <SettingsRow
            v-if="tpSlEnabled"
            label="止盈比例"
            description="价格相对买入价上涨到该比例时卖出。"
            :compact="compactMode"
            :error="errors.takeProfitPct"
          >
            <NumberInputWithUnit v-model="form.takeProfitPct" unit="%" />
          </SettingsRow>
          <SettingsRow
            v-if="tpSlEnabled"
            label="止损比例"
            description="价格相对买入价下跌到该比例时卖出。"
            :compact="compactMode"
            :error="errors.stopLossPct"
          >
            <NumberInputWithUnit v-model="form.stopLossPct" unit="%" />
          </SettingsRow>
          <SettingsRow
            v-if="tpSlEnabled"
            label="止盈滑点"
            description="止盈触发后的卖出滑点限制。"
            :compact="compactMode"
            :error="errors.takeProfitSlippagePct"
          >
            <NumberInputWithUnit v-model="form.takeProfitSlippagePct" unit="%" />
          </SettingsRow>
        </SettingsCard>

        <SettingsCard label="余额止盈 / 止损" :compact="compactMode">
          <SettingsRow
            label="余额止盈"
            description="账户浮盈达到该金额后停止或卖出。"
            :compact="compactMode"
            :error="errors.balanceTakeProfitUsd"
          >
            <NumberInputWithUnit v-model="form.balanceTakeProfitUsd" unit="USD" />
          </SettingsRow>
          <SettingsRow
            label="余额止损"
            description="账户浮亏达到该金额后停止或卖出。"
            :compact="compactMode"
            :error="errors.balanceStopLossUsd"
          >
            <NumberInputWithUnit v-model="form.balanceStopLossUsd" unit="USD" />
          </SettingsRow>
        </SettingsCard>

        <SettingsCard label="市场配置" :compact="compactMode">
          <SettingsRow
            label="单市场最大花费"
            description="单个市场中 Yes 或 No 的最大买入总金额。"
            :compact="compactMode"
            :error="errors.marketMaxExposure"
          >
            <NumberInputWithUnit v-model="form.marketMaxExposure" unit="USD" />
          </SettingsRow>
          <SettingsRow
            label="做大市场数"
            description="同一时间最多允许参与的市场数量。"
            :compact="compactMode"
            :error="errors.concurrentLimit"
          >
            <NumberInputWithUnit v-model="form.concurrentLimit" unit="个" inputmode="numeric" />
          </SettingsRow>
          <SettingsRow label="指定市场类型" description="只跟单指定类型的市场。" :compact="compactMode">
            <TagSelector v-model="marketTags" :options="marketTagOptions" />
          </SettingsRow>
        </SettingsCard>

        <SettingsCard label="关键词设置" :compact="compactMode">
          <SettingsRow
            label="过滤关键词"
            description="如果目标市场包含这些关键词，则不会跟单。"
            :compact="compactMode"
          >
            <button type="button" class="keyword-config-btn" @click="keywordModal = 'filter'">
              设置
              <span>{{ filterKeywords.length }}</span>
            </button>
          </SettingsRow>
          <SettingsRow
            label="包含关键词"
            description="只有目标市场包含这些关键词时才会跟单，优先级高于过滤关键词。"
            :compact="compactMode"
          >
            <button type="button" class="keyword-config-btn" @click="keywordModal = 'include'">
              设置
              <span>{{ includeKeywords.length }}</span>
            </button>
          </SettingsRow>
        </SettingsCard>
      </div>
    </SettingsSection>

    <KeywordModal
      v-model="filterKeywords"
      :open="keywordModal === 'filter'"
      title="过滤关键词"
      description="目标市场命中这些词时不跟单。"
      @close="closeKeywordModal"
      @confirm="closeKeywordModal"
    />
    <KeywordModal
      v-model="includeKeywords"
      :open="keywordModal === 'include'"
      title="包含关键词"
      description="目标市场命中这些词时才允许跟单。"
      @close="closeKeywordModal"
      @confirm="closeKeywordModal"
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
