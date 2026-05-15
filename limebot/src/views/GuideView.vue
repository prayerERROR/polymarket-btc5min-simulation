<!-- 任务页，管理跟单任务的创建、编辑、复制、启停和批量操作。 -->
<script setup>
import { computed, onMounted, onUnmounted, reactive, ref, watch } from 'vue'
import { RouterLink } from 'vue-router'
import ConnectGate from '../components/ConnectGate.vue'

const tasks = ref([])
const wallets = ref([])
const query = ref('')
const isLoading = ref(false)
const isSubmitting = ref(false)
const showEditor = ref(false)
const editorMode = ref('single')
const editingTaskId = ref('')
const toast = ref('')
const errorText = ref('')
const modalSections = reactive({
  basics: false,
  amount: false,
  behavior: false,
  templates: false,
})

const namedConfigs = ref([])

async function loadNamedConfigs() {
  try {
    const res = await fetch('/api/configs/named')
    const data = await res.json()
    namedConfigs.value = (data.configs || []).filter((config) => config.configType !== 'system')
  } catch (e) {
    // ignore
  }
}

function importFromConfig(config, form) {
  const json = config.configJson
  form.taskType = config.configType === 'pro' ? 'pro' : 'normal'
  if (config.targetUser || json.targetUser || json.targetWallet) {
    form.targetUser = config.targetUser || json.targetUser || json.targetWallet
  }

  if (config.configType === 'pro') {
    form.amountMode = json.amountMode || 'ratio'
    form.fixedAmount = json.fixedAmount || '25'
    form.copyRatio = json.copyRatio || '35'
    form.slippagePct = json.maxSlippagePct || '10'
  } else {
    form.amountMode = json.ratioMode !== false ? 'ratio' : 'fixed'
    form.fixedAmount = json.minBuyAmount || '10'
    form.copyRatio = json.copyRatio || '50'
    form.slippagePct = json.slippagePct || '10'
  }

  showToast(`已导入配置: ${config.name}`)
}

const quickForm = reactive(defaultTaskForm())
const taskForm = reactive(defaultTaskForm())

let toastTimer

const authToken = ref(localStorage.getItem('folo_token') || '')
const isLoggedIn = computed(() => !!authToken.value)

function syncAuth() {
  authToken.value = localStorage.getItem('folo_token') || ''
}

const filteredTasks = computed(() => {
  const keyword = query.value.trim().toLowerCase()
  if (!keyword) {
    return tasks.value
  }

  return tasks.value.filter((task) =>
    [task.name, task.taskType, task.targetUser, task.amountMode, task.status]
      .filter(Boolean)
      .some((value) => String(value).toLowerCase().includes(keyword)),
  )
})

const runningCount = computed(() => tasks.value.filter((task) => task.status === 'running').length)
const proCount = computed(() => tasks.value.filter((task) => task.taskType === 'pro').length)

function defaultTaskForm() {
  return {
    name: '',
    taskType: 'normal',
    targetUser: '',
    batchTargets: '',
    amountMode: 'ratio',
    fixedAmount: '10',
    copyRatio: '50',
    slippagePct: '10',
    walletId: '',
    buyMode: 'fixed',
    followSell: false,
    reverseMode: false,
  }
}

function assignForm(target, source = {}) {
  Object.assign(target, defaultTaskForm(), {
    name: source.name || '',
    taskType: source.taskType || 'normal',
    targetUser: source.targetUser || '',
    batchTargets: '',
    amountMode: source.amountMode || 'ratio',
    fixedAmount: source.fixedAmount || '10',
    copyRatio: source.copyRatio || '50',
    slippagePct: source.slippagePct || '10',
    walletId: source.walletId || '',
    buyMode: source.buyMode || (source.amountMode === 'ratio' ? 'percentage' : 'fixed'),
    followSell: source.followSell || false,
    reverseMode: source.reverseMode || false,
  })
}

function maskAddress(address) {
  if (!address || address.length < 12) {
    return address || '-'
  }
  return `${address.slice(0, 6)}...${address.slice(-4)}`
}

function taskTypeLabel(type) {
  return '统一配置'
}

function statusLabel(status) {
  return status === 'running' ? '运行中' : '已停止'
}

function amountModeLabel(mode) {
  return mode === 'fixed' ? '固定金额' : '按比例'
}

function showToast(message) {
  toast.value = message
  if (toastTimer) {
    clearTimeout(toastTimer)
  }
  toastTimer = window.setTimeout(() => {
    toast.value = ''
  }, 2600)
}

async function readJson(response) {
  const data = await response.json().catch(() => ({}))
  if (!response.ok) {
    throw new Error(data.error || '请求失败')
  }
  return data
}

async function loadTasks() {
  isLoading.value = true
  try {
    const data = await readJson(await fetch('/api/tasks'))
    tasks.value = data.tasks || []
  } catch (error) {
    showToast(error.message || '读取任务失败')
  } finally {
    isLoading.value = false
  }
}

async function loadWallets() {
  try {
    const data = await readJson(await fetch('/api/wallets'))
    wallets.value = data.wallets || []
  } catch (error) {
    console.error('读取钱包失败', error)
  }
}

function validateForm(form, requireTarget = true) {
  const target = form.targetUser.trim()
  if (requireTarget && !/^0x[a-fA-F0-9]{40}$/.test(target)) {
    return '请输入合法目标钱包地址'
  }
  const numberFields = [
    ['slippagePct', '滑点'],
    [form.amountMode === 'fixed' ? 'fixedAmount' : 'copyRatio', form.amountMode === 'fixed' ? '固定金额' : '跟单比例'],
  ]

  for (const [key, label] of numberFields) {
    const value = String(form[key] || '').trim()
    if (!value || Number.isNaN(Number(value))) {
      return `${label}必须是数字`
    }
    if (Number(value) < 0) {
      return `${label}不能小于 0`
    }
  }

  return ''
}

function taskPayload(form, targetOverride = '') {
  const targetUser = targetOverride || form.targetUser.trim()
  const taskType = form.taskType || 'normal'
  return {
    name: form.name.trim() || '跟单任务',
    taskType,
    targetUser,
    amountMode: form.amountMode,
    fixedAmount: form.fixedAmount,
    copyRatio: form.copyRatio,
    slippagePct: form.slippagePct,
    walletId: form.walletId || undefined,
    config: {
      source: 'tasks-page',
    },
  }
}

function toggleModalSection(section) {
  modalSections[section] = !modalSections[section]
}

async function createTaskFromForm(form, targetOverride = '') {
  const payload = taskPayload(form, targetOverride)
  return readJson(
    await fetch('/api/tasks', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    }),
  )
}

async function saveQuickTask(startAfterSave = false) {
  errorText.value = validateForm(quickForm)
  if (errorText.value) {
    showToast(errorText.value)
    return
  }

  isSubmitting.value = true
  try {
    const data = await createTaskFromForm(quickForm)
    await loadTasks()
    if (startAfterSave && data.task?.taskId) {
      await startTask(data.task)
    } else {
      showToast('任务已创建')
    }
  } catch (error) {
    showToast(error.message || '创建任务失败')
  } finally {
    isSubmitting.value = false
  }
}

async function openCreate(mode = 'single') {
  editorMode.value = mode
  editingTaskId.value = ''
  assignForm(taskForm)
  Object.assign(modalSections, { basics: false, amount: false, behavior: false, templates: false })
  errorText.value = ''
  showEditor.value = true
}

function openEdit(task) {
  editorMode.value = 'single'
  editingTaskId.value = task.taskId
  assignForm(taskForm, task)
  Object.assign(modalSections, { basics: false, amount: false, behavior: false, templates: false })
  errorText.value = ''
  showEditor.value = true
}

async function saveEditor() {
  errorText.value = ''

  if (editorMode.value === 'batch') {
    const targets = taskForm.batchTargets
      .split(/[\s,，]+/)
      .map((item) => item.trim())
      .filter(Boolean)

    if (!targets.length) {
      errorText.value = '请输入至少一个目标钱包地址'
      return
    }
    const badTarget = targets.find((target) => !/^0x[a-fA-F0-9]{40}$/.test(target))
    if (badTarget) {
      errorText.value = `地址格式不正确：${badTarget}`
      return
    }
    const numberError = validateForm({ ...taskForm, targetUser: targets[0] })
    if (numberError) {
      errorText.value = numberError
      return
    }

    isSubmitting.value = true
    try {
      for (const target of targets) {
        await createTaskFromForm(taskForm, target)
      }
      showEditor.value = false
      await loadTasks()
      showToast(`已批量创建 ${targets.length} 个任务`)
    } catch (error) {
      errorText.value = error.message || '批量创建失败'
    } finally {
      isSubmitting.value = false
    }
    return
  }

  errorText.value = validateForm(taskForm)
  if (errorText.value) {
    return
  }

  isSubmitting.value = true
  try {
    const method = editingTaskId.value ? 'PUT' : 'POST'
    const url = editingTaskId.value ? `/api/tasks/${encodeURIComponent(editingTaskId.value)}` : '/api/tasks'
    await readJson(
      await fetch(url, {
        method,
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(taskPayload(taskForm)),
      }),
    )
    showEditor.value = false
    await loadTasks()
    showToast(editingTaskId.value ? '任务已更新' : '任务已创建')
  } catch (error) {
    errorText.value = error.message || '保存任务失败'
  } finally {
    isSubmitting.value = false
  }
}

async function startTask(task) {
  isSubmitting.value = true
  try {
    await readJson(await fetch(`/api/tasks/${encodeURIComponent(task.taskId)}/start`, { method: 'POST' }))
    await loadTasks()
    showToast(`${task.name} 已启动`)
  } catch (error) {
    showToast(error.message || '启动失败')
  } finally {
    isSubmitting.value = false
  }
}

async function stopTask(task) {
  isSubmitting.value = true
  try {
    await readJson(await fetch(`/api/tasks/${encodeURIComponent(task.taskId)}/stop`, { method: 'POST' }))
    await loadTasks()
    showToast(`${task.name} 已停止`)
  } catch (error) {
    showToast(error.message || '停止失败')
  } finally {
    isSubmitting.value = false
  }
}

async function copyTask(task) {
  try {
    await readJson(await fetch(`/api/tasks/${encodeURIComponent(task.taskId)}/copy`, { method: 'POST' }))
    await loadTasks()
    showToast('任务已复制')
  } catch (error) {
    showToast(error.message || '复制失败')
  }
}

async function deleteTask(task) {
  try {
    await readJson(await fetch(`/api/tasks/${encodeURIComponent(task.taskId)}`, { method: 'DELETE' }))
    tasks.value = tasks.value.filter((item) => item.taskId !== task.taskId)
    showToast('任务已删除')
  } catch (error) {
    showToast(error.message || '删除失败')
  }
}

async function startAllTasks() {
  isSubmitting.value = true
  try {
    const data = await readJson(await fetch('/api/tasks/start-all', { method: 'POST' }))
    await loadTasks()
    showToast(`已启动 ${data.affected || 0} 个任务`)
  } catch (error) {
    showToast(error.message || '全部启动失败')
  } finally {
    isSubmitting.value = false
  }
}

async function stopAllTasks() {
  isSubmitting.value = true
  try {
    const data = await readJson(await fetch('/api/tasks/stop-all', { method: 'POST' }))
    await loadTasks()
    showToast(`已停止 ${data.affected || 0} 个任务`)
  } catch (error) {
    showToast(error.message || '全部停止失败')
  } finally {
    isSubmitting.value = false
  }
}

onMounted(() => {
  window.addEventListener('storage', syncAuth)
  window.addEventListener('tg-login', syncAuth)
  window.addEventListener('tg-logout', syncAuth)
  if (authToken.value) {
    loadTasks()
    loadWallets()
    loadNamedConfigs()
  }
})

watch(authToken, (token, previous) => {
  if (token && !previous) {
    loadTasks()
    loadWallets()
    loadNamedConfigs()
  }
})

onUnmounted(() => {
  if (toastTimer) {
    clearTimeout(toastTimer)
  }
  window.removeEventListener('storage', syncAuth)
  window.removeEventListener('tg-login', syncAuth)
  window.removeEventListener('tg-logout', syncAuth)
})
</script>

<template>
  <ConnectGate
    v-if="!isLoggedIn"
    title="连接钱包以继续"
    description="连接 Telegram 或钱包后，才可以继续创建、启动和管理跟单任务。"
  />
  <section v-else class="task-page">
    <div class="task-page__tabs">
      <nav class="module-subnav" aria-label="任务模块导航">
        <RouterLink to="/tasks" class="module-subnav__item module-subnav__item--active">任务</RouterLink>
        <RouterLink to="/settings" class="module-subnav__item">配置</RouterLink>
      </nav>
    </div>

    <article class="task-quick-card">
      <label>
        <span>目标钱包</span>
        <input v-model="quickForm.targetUser" type="text" placeholder="0x..." spellcheck="false" />
      </label>
      <div class="task-metrics-inline">
        <span><strong>{{ tasks.length }}</strong> 总任务</span>
        <span><strong>{{ runningCount }}</strong> 运行中</span>
      </div>
      <label>
        <span>执行钱包</span>
        <select v-model="quickForm.walletId">
          <option value="">默认主钱包</option>
          <option v-for="w in wallets" :key="w.id" :value="w.id">{{ w.name }} ({{ maskAddress(w.polymarketWallet || w.ownerAddress) }})</option>
        </select>
      </label>
      <label>
        <span>金额模式</span>
        <select v-model="quickForm.amountMode">
          <option value="ratio">按比例</option>
          <option value="fixed">固定金额</option>
        </select>
      </label>
      <label v-if="quickForm.amountMode === 'ratio'">
        <span>跟单比例</span>
        <div class="task-input-unit">
          <input v-model="quickForm.copyRatio" type="text" inputmode="decimal" />
          <em>%</em>
        </div>
      </label>
      <label v-else>
        <span>固定金额</span>
        <div class="task-input-unit">
          <input v-model="quickForm.fixedAmount" type="text" inputmode="decimal" />
          <em>USD</em>
        </div>
      </label>
      <label>
        <span>滑点</span>
        <div class="task-input-unit">
          <input v-model="quickForm.slippagePct" type="text" inputmode="decimal" />
          <em>%</em>
        </div>
      </label>
      <div class="task-quick-actions">
        <button type="button" class="task-btn task-btn--primary" :disabled="isSubmitting" @click="saveQuickTask(true)">启动</button>
        <button type="button" class="task-btn" :disabled="isSubmitting" @click="saveQuickTask(false)">保存任务</button>
        <button type="button" class="task-btn" :disabled="isSubmitting" @click="openCreate('single')">高级创建</button>
      </div>
    </article>

    <section class="task-table-card">
      <div class="task-toolbar">
        <div class="task-search">
          <span>⌕</span>
          <input v-model="query" type="text" placeholder="搜索..." />
        </div>
        <div class="task-toolbar-actions">
          <button type="button" class="task-btn" @click="openCreate('single')">＋ 创建</button>
          <button type="button" class="task-btn" @click="openCreate('batch')">＋ 批量创建</button>
          <button type="button" class="task-btn task-btn--primary" :disabled="isSubmitting || !tasks.length" @click="startAllTasks">▶ 全部启动</button>
          <button type="button" class="task-btn task-btn--danger" :disabled="isSubmitting || !tasks.length" @click="stopAllTasks">■ 全部停止</button>
        </div>
      </div>

      <div class="task-table-head">
        <span>配置名称</span>
        <span>类型</span>
        <span>目标钱包</span>
        <span>执行钱包</span>
        <span>金额模式</span>
        <span>跟单比例</span>
        <span>滑点</span>
        <span>交易次数</span>
        <span>状态</span>
        <span></span>
      </div>

      <div class="task-list">
        <div v-if="!filteredTasks.length" class="task-empty">
          {{ isLoading ? '正在读取任务...' : '暂无任务，创建一个跟单任务开始。' }}
        </div>

        <div v-for="task in filteredTasks" :key="task.taskId" class="task-row">
          <div class="task-name-cell">
            <strong>{{ task.name }}</strong>
            <small>{{ task.updatedAt || task.createdAt || '未同步' }}</small>
          </div>
          <span :class="['task-type-badge', { 'task-type-badge--pro': task.taskType === 'pro' }]">
            {{ taskTypeLabel(task.taskType) }}
          </span>
          <span class="task-address">{{ maskAddress(task.targetUser) }}</span>
          <span class="task-address">{{ wallets.find(w => w.id === task.walletId)?.name || '默认主钱包' }}</span>
          <span>{{ amountModeLabel(task.amountMode) }}</span>
          <span>{{ task.amountMode === 'fixed' ? `$ ${task.fixedAmount}` : `${task.copyRatio}%` }}</span>
          <span>{{ task.slippagePct }}%</span>
          <span>{{ task.tradeCount || 0 }}</span>
          <span :class="['task-status', { 'task-status--running': task.status === 'running' }]">
            {{ statusLabel(task.status) }}
          </span>
          <div class="task-row-actions">
            <button
              type="button"
              class="task-icon-btn task-icon-btn--play"
              :disabled="isSubmitting"
              :title="task.status === 'running' ? '停止' : '启动'"
              @click="task.status === 'running' ? stopTask(task) : startTask(task)"
            >
              {{ task.status === 'running' ? '■' : '▶' }}
            </button>
            <button type="button" class="task-icon-btn" title="编辑" @click="openEdit(task)">✎</button>
            <button type="button" class="task-icon-btn" title="复制" @click="copyTask(task)">⧉</button>
            <button type="button" class="task-icon-btn task-icon-btn--danger" title="删除" @click="deleteTask(task)">⌫</button>
          </div>
        </div>
      </div>
    </section>

    <div v-if="showEditor" class="task-modal-backdrop" @click.self="showEditor = false">
      <form class="task-modal" @submit.prevent="saveEditor">
        <div class="task-modal-head">
          <div>
            <h2>{{ editorMode === 'batch' ? '批量创建跟单任务' : editingTaskId ? '编辑跟单任务' : '创建跟单任务' }}</h2>
            <p class="task-modal-copy">创建新的跟单任务，复制目标钱包的交易。</p>
          </div>
          <button type="button" class="task-modal-close" aria-label="关闭" @click="showEditor = false">×</button>
        </div>

        <div class="task-builder-panel">
          <div class="task-builder-grid">
            <label class="task-builder-field">
              <span>钱包 <i>i</i></span>
              <select v-model="taskForm.walletId">
                <option value="">Select a wallet</option>
                <option v-for="w in wallets" :key="w.id" :value="w.id">{{ w.name }} ({{ maskAddress(w.polymarketWallet || w.ownerAddress) }})</option>
              </select>
            </label>

            <label class="task-builder-field">
              <span>配置名称 <i>i</i></span>
              <input v-model="taskForm.name" type="text" placeholder="N/A" />
            </label>

            <label v-if="editorMode === 'single'" class="task-builder-field task-builder-field--wide">
              <span>目标地址 <i>i</i></span>
              <input v-model="taskForm.targetUser" type="text" placeholder="N/A" spellcheck="false" />
            </label>
            <label v-else class="task-builder-field task-builder-field--wide">
              <span>目标地址 <i>i</i></span>
              <textarea v-model="taskForm.batchTargets" rows="4" placeholder="每行一个 0x 地址，也支持逗号分隔"></textarea>
            </label>

            <div class="task-builder-field">
              <span>买入 <i>i</i></span>
              <div class="task-segment-control">
                <button
                  type="button"
                  :class="{ active: taskForm.buyMode === 'exact' }"
                  @click="taskForm.buyMode = 'exact'; taskForm.amountMode = 'fixed'"
                >
                  精确
                </button>
                <button
                  type="button"
                  :class="{ active: taskForm.amountMode === 'fixed' && taskForm.buyMode !== 'exact' }"
                  @click="taskForm.buyMode = 'fixed'; taskForm.amountMode = 'fixed'"
                >
                  固定
                </button>
                <button
                  type="button"
                  :class="{ active: taskForm.amountMode === 'ratio' }"
                  @click="taskForm.buyMode = 'percentage'; taskForm.amountMode = 'ratio'"
                >
                  百分比
                </button>
              </div>
            </div>

            <label class="task-builder-field">
              <span>买入金额 <i>i</i></span>
              <div class="task-input-unit task-input-unit--asset">
                <input
                  v-if="taskForm.amountMode === 'ratio'"
                  v-model="taskForm.copyRatio"
                  type="text"
                  inputmode="decimal"
                  placeholder="N/A"
                />
                <input
                  v-else
                  v-model="taskForm.fixedAmount"
                  type="text"
                  inputmode="decimal"
                  placeholder="N/A"
                />
                <em>{{ taskForm.amountMode === 'ratio' ? '%' : '$' }}</em>
              </div>
            </label>

            <label class="task-builder-field task-builder-toggle">
              <span>跟随卖出 <i>i</i></span>
              <input v-model="taskForm.followSell" type="checkbox" />
            </label>

            <label class="task-builder-field task-builder-toggle">
              <span>反向模式 <i>i</i></span>
              <input v-model="taskForm.reverseMode" type="checkbox" />
            </label>
          </div>

          <div v-if="namedConfigs.length" class="task-builder-import settings-dropdown">
            <button type="button" class="task-builder-row">
              <span>模板导入</span>
              <strong>从配置导入</strong>
              <i>›</i>
            </button>
            <div class="settings-dropdown-menu">
              <button
                v-for="c in namedConfigs"
                :key="c.id"
                type="button"
                class="settings-dropdown-item"
                @click="importFromConfig(c, taskForm)"
              >
                {{ c.name }}
              </button>
            </div>
          </div>

          <button type="button" class="task-builder-row" @click="toggleModalSection('behavior')">
            <span>任务定时</span>
            <i>›</i>
          </button>

          <div v-if="modalSections.behavior" class="task-builder-subpanel">
            <label class="task-builder-field">
              <span>滑点 <i>i</i></span>
              <div class="task-input-unit">
                <input v-model="taskForm.slippagePct" type="text" inputmode="decimal" />
                <em>%</em>
              </div>
            </label>
          </div>

          <button type="button" class="task-builder-row" @click="toggleModalSection('basics')">
            <span>目标设置</span>
            <i>›</i>
          </button>

          <div v-if="modalSections.basics" class="task-builder-subpanel">
            <div class="task-editor-note">
              <strong>更多目标设置</strong>
              <span>目标地址、执行钱包和配置名称已在上方填写。更细的止盈止损、方向和市场配置可在跟单配置页维护。</span>
            </div>
          </div>

          <button type="button" class="task-builder-row" @click="toggleModalSection('templates')">
            <span>代币过滤</span>
            <i>›</i>
          </button>

          <div v-if="modalSections.templates" class="task-builder-subpanel">
            <div class="task-editor-note">
              <strong>代币过滤沿用跟单配置</strong>
              <span>创建任务先保存核心执行参数，代币白名单、黑名单和关键词过滤在配置页统一管理。</span>
            </div>
          </div>

          <button type="button" class="task-builder-row" @click="toggleModalSection('amount')">
            <span>手续费设置</span>
            <i>›</i>
          </button>

          <div v-if="modalSections.amount" class="task-builder-subpanel">
            <div class="task-editor-note">
              <strong>平台手续费</strong>
              <span>手续费按照系统配置结算。当前任务只需要设置买入金额和滑点。</span>
            </div>
          </div>
        </div>

        <p v-if="errorText" class="task-error">{{ errorText }}</p>

        <div class="task-modal-actions">
          <button type="button" class="task-btn" @click="showEditor = false">取消</button>
          <button type="submit" class="task-btn task-btn--primary" :disabled="isSubmitting">
            {{ isSubmitting ? '保存中' : '确认' }}
          </button>
        </div>
      </form>
    </div>

    <transition name="toast-fade">
      <div v-if="toast" class="settings-toast">{{ toast }}</div>
    </transition>
  </section>
</template>
