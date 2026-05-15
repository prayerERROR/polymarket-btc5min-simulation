<!-- 钱包页，管理钱包创建、导入、余额查询和钱包级跟单。 -->
<script setup>
import { computed, onMounted, onUnmounted, reactive, ref, watch } from 'vue'
import ConfirmModal from '../components/ConfirmModal.vue'
import ConnectGate from '../components/ConnectGate.vue'

const wallets = ref([])
const showImport = ref(false)
const isLoading = ref(false)
const isCreating = ref(false)
const importForm = reactive({
  name: '',
  secret: '',
  polymarketWallet: '',
})
const importError = ref('')
const toast = ref('')
const createdSecret = ref(null)
const bridgeDeposit = reactive({
  open: false,
  loading: false,
  error: '',
  wallet: null,
  data: null,
  assets: [],
  selectedToken: '',
  selectedAssetKey: '',
  statusLoading: false,
  statusError: '',
  statusData: null,
})

const modal = reactive({
  open: false,
  title: '',
  description: '',
  showInput: false,
  inputValue: '',
  confirmText: '确认',
  danger: false,
  onConfirm: null,
})

const editingId = ref(null)
const editingName = ref('')

let toastTimer

const authToken = ref(localStorage.getItem('folo_token') || '')
const isLoggedIn = computed(() => !!authToken.value)

const totalWallets = computed(() => wallets.value.length)
const totalBalance = computed(() =>
  wallets.value
    .reduce((sum, wallet) => sum + Number(wallet.pUsdBalance || wallet.balance || 0) + Number(wallet.positionValue || 0), 0)
    .toFixed(2),
)

const preferredBridgeTokens = ['USDC', 'USDC.e', 'ETH', 'BTC', 'DAI', 'BNB', 'MATIC', 'SOL', 'ARB', 'OP']

const bridgeTokenOptions = computed(() => {
  const symbols = new Set()
  bridgeDeposit.assets.forEach((asset) => {
    if (asset.token?.symbol) {
      symbols.add(asset.token.symbol)
    }
  })
  const available = preferredBridgeTokens.filter((symbol) => symbols.has(symbol))
  const fallback = [...symbols].filter((symbol) => !preferredBridgeTokens.includes(symbol)).sort((a, b) => a.localeCompare(b))
  return [...available, ...fallback].slice(0, 10)
})

const bridgeChainOptions = computed(() =>
  bridgeDeposit.assets
    .filter((asset) => asset.token?.symbol === bridgeDeposit.selectedToken)
    .sort((a, b) => Number(a.minCheckoutUsd || 0) - Number(b.minCheckoutUsd || 0)),
)

const selectedBridgeAsset = computed(() =>
  bridgeDeposit.assets.find((asset) => bridgeAssetKey(asset) === bridgeDeposit.selectedAssetKey) || bridgeChainOptions.value[0] || null,
)

const selectedBridgeAddressKey = computed(() => addressKeyForChain(selectedBridgeAsset.value?.chainName))

const selectedBridgeAddress = computed(() => {
  const key = selectedBridgeAddressKey.value
  return bridgeDeposit.data?.address?.[key] || ''
})

const bridgeQrUrl = computed(() => {
  if (!selectedBridgeAddress.value) {
    return ''
  }
  return `https://api.qrserver.com/v1/create-qr-code/?size=220x220&data=${encodeURIComponent(selectedBridgeAddress.value)}`
})

function maskAddress(address) {
  if (!address || address.length < 12) {
    return address || '-'
  }

  return `${address.slice(0, 6)}...${address.slice(-4)}`
}

function polygonUrl(address) {
  return `https://polygonscan.com/address/${address}`
}

function polymarketUrl(address) {
  return `https://polymarket.com/profile/${address}`
}

function polymarketDepositUrl(address) {
  return `https://polymarket.com/deposit?address=${address}`
}

function polymarketMarketsUrl() {
  return 'https://polymarket.com/markets'
}

function syncAuth() {
  authToken.value = localStorage.getItem('folo_token') || ''
}

const bridgeChainLabels = {
  evm: 'EVM 链',
  svm: 'Solana',
  btc: 'Bitcoin',
  tvm: 'Tron',
}

function bridgeAssetKey(asset) {
  return `${asset.chainId || asset.chainName}:${asset.token?.address || asset.token?.symbol}`
}

function addressKeyForChain(chainName = '') {
  const normalized = chainName.toLowerCase()
  if (normalized.includes('solana')) return 'svm'
  if (normalized.includes('bitcoin')) return 'btc'
  if (normalized.includes('tron')) return 'tvm'
  return 'evm'
}

function bridgeChainLabel(asset) {
  if (!asset) return '-'
  return `${asset.chainName} · Min $${asset.minCheckoutUsd ?? '-'}`
}

function signatureTypeLabel(value) {
  const labels = {
    0: 'EOA · ST0',
    1: 'Proxy · ST1',
    2: 'Safe · ST2',
    3: 'Deposit · ST3',
  }
  return labels[Number(value)] || '未识别'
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

async function loadWallets() {
  isLoading.value = true
  try {
    const data = await readJson(await fetch('/api/wallets'))
    wallets.value = data.wallets || []
  } catch (error) {
    showToast(error.message || '读取钱包失败')
  } finally {
    isLoading.value = false
  }
}

async function createWallet() {
  isCreating.value = true
  createdSecret.value = null

  try {
    const data = await readJson(
      await fetch('/api/wallet/create', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          name: `W${wallets.value.length + 1}`,
          deployPolymarketWallet: true,
        }),
      }),
    )

    if (data.wallet) {
      wallets.value = [data.wallet, ...wallets.value.filter((wallet) => wallet.id !== data.wallet.id)]
    }
    if (data.privateKey) {
      createdSecret.value = {
        address: data.wallet?.ownerAddress,
        privateKey: data.privateKey,
        warning: data.warning,
      }
    }
    showToast(data.warning || '真实 Polygon 钱包已创建')
  } catch (error) {
    showToast(error.message || '创建钱包失败')
  } finally {
    isCreating.value = false
  }
}

async function importWallet() {
  importError.value = ''

  if (importForm.secret.trim().length < 8) {
    importError.value = '请输入私钥或 Polymarket 钱包地址'
    return
  }

  try {
    const data = await readJson(
      await fetch('/api/wallet/import', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          name: importForm.name,
          secret: importForm.secret,
          polymarketWallet: importForm.polymarketWallet,
        }),
      }),
    )

    if (data.wallet) {
      wallets.value = [data.wallet, ...wallets.value.filter((wallet) => wallet.id !== data.wallet.id)]
    }
    importForm.name = ''
    importForm.secret = ''
    importForm.polymarketWallet = ''
    showImport.value = false
    showToast(data.warning || '钱包已导入，余额已从 Polymarket 读取')
  } catch (error) {
    importError.value = error.message || '导入钱包失败'
  }
}

async function exportPrivateKey(wallet) {
  try {
    const data = await readJson(
      await fetch(`/api/wallet/${encodeURIComponent(wallet.id)}/export`, {
        method: 'GET',
      }),
    )
    if (data.privateKey) {
      modal.title = '导出私钥'
      modal.description = `钱包 [${wallet.name}] 的私钥如下。请务必保存在安全的地方，切勿泄露给他人。`
      modal.showInput = true
      modal.inputValue = data.privateKey
      modal.confirmText = '复制私钥'
      modal.danger = false
      modal.onConfirm = () => {
        copyAddress(data.privateKey)
        modal.open = false
      }
      modal.open = true
    }
  } catch (error) {
    showToast(error.message || '获取私钥失败')
  }
}

function openRemoveModal(id) {
  modal.title = '删除钱包'
  modal.description = '确定要删除此钱包吗？此操作不可撤销，删除后无法使用该钱包进行跟单。'
  modal.showInput = false
  modal.danger = true
  modal.confirmText = '确定删除'
  modal.onConfirm = () => {
    executeRemoveWallet(id)
    modal.open = false
  }
  modal.open = true
}

async function executeRemoveWallet(id) {
  try {
    await readJson(
      await fetch(`/api/wallet/${encodeURIComponent(id)}`, {
        method: 'DELETE',
      }),
    )
    wallets.value = wallets.value.filter((wallet) => wallet.id !== id)
    showToast('钱包已移除')
  } catch (error) {
    showToast(error.message || '移除钱包失败')
  }
}

function startEditName(wallet) {
  editingId.value = wallet.id
  editingName.value = wallet.name
}

async function saveEditName(wallet) {
  if (!editingName.value.trim() || editingName.value === wallet.name) {
    editingId.value = null
    return
  }
  try {
    await readJson(
      await fetch(`/api/wallet/${encodeURIComponent(wallet.id)}/name`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ name: editingName.value }),
      }),
    )
    wallet.name = editingName.value
    showToast('名称已更新')
  } catch (error) {
    showToast(error.message || '更新失败')
  } finally {
    editingId.value = null
  }
}

function cancelEditName() {
  editingId.value = null
}


async function copyAddress(address) {
  if (navigator.clipboard?.writeText && address) {
    await navigator.clipboard.writeText(address)
    showToast('地址已复制')
  }
}

async function openBridgeDeposit(wallet) {
  bridgeDeposit.open = true
  bridgeDeposit.loading = true
  bridgeDeposit.error = ''
  bridgeDeposit.wallet = wallet
  bridgeDeposit.data = null
  bridgeDeposit.assets = []
  bridgeDeposit.selectedToken = ''
  bridgeDeposit.selectedAssetKey = ''
  bridgeDeposit.statusData = null
  bridgeDeposit.statusError = ''

  try {
    const [depositData, assetsData] = await Promise.all([
      readJson(
        await fetch(`/api/wallet/${encodeURIComponent(wallet.id)}/bridge/deposit`, {
          method: 'POST',
        }),
      ),
      readJson(await fetch('/api/bridge/supported-assets')),
    ])
    bridgeDeposit.data = depositData
    bridgeDeposit.assets = assetsData.supportedAssets || []
    bridgeDeposit.selectedToken = bridgeDeposit.assets.some((asset) => asset.token?.symbol === 'USDC')
      ? 'USDC'
      : bridgeTokenOptions.value[0] || ''
    const preferredAsset =
      bridgeDeposit.assets.find(
        (asset) => asset.token?.symbol === bridgeDeposit.selectedToken && asset.chainName === 'Polygon',
      ) || bridgeChainOptions.value[0]
    bridgeDeposit.selectedAssetKey = preferredAsset ? bridgeAssetKey(preferredAsset) : ''
  } catch (error) {
    bridgeDeposit.error = error.message || '创建充值地址失败'
  } finally {
    bridgeDeposit.loading = false
  }
}

function selectBridgeToken(symbol) {
  bridgeDeposit.selectedToken = symbol
  const nextAsset = bridgeChainOptions.value[0]
  bridgeDeposit.selectedAssetKey = nextAsset ? bridgeAssetKey(nextAsset) : ''
  bridgeDeposit.statusData = null
  bridgeDeposit.statusError = ''
}

async function refreshBridgeStatus() {
  if (!selectedBridgeAddress.value) {
    return
  }
  bridgeDeposit.statusLoading = true
  bridgeDeposit.statusError = ''
  try {
    bridgeDeposit.statusData = await readJson(
      await fetch(`/api/bridge/status/${encodeURIComponent(selectedBridgeAddress.value)}`),
    )
  } catch (error) {
    bridgeDeposit.statusError = error.message || '查询充值状态失败'
  } finally {
    bridgeDeposit.statusLoading = false
  }
}

function closeBridgeDeposit() {
  bridgeDeposit.open = false
  bridgeDeposit.loading = false
  bridgeDeposit.error = ''
  bridgeDeposit.wallet = null
  bridgeDeposit.data = null
  bridgeDeposit.assets = []
  bridgeDeposit.selectedToken = ''
  bridgeDeposit.selectedAssetKey = ''
  bridgeDeposit.statusLoading = false
  bridgeDeposit.statusError = ''
  bridgeDeposit.statusData = null
}

onMounted(() => {
  window.addEventListener('storage', syncAuth)
  window.addEventListener('tg-login', syncAuth)
  window.addEventListener('tg-logout', syncAuth)
  if (authToken.value) {
    loadWallets()
  }
})

watch(authToken, (token, previous) => {
  if (token && !previous) {
    loadWallets()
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
    description="连接 Telegram 或钱包后，才可以继续查看余额、导入钱包和发起充值。"
  />
  <section v-else class="wallet-page">
    <div class="module-subnav">
      <div class="module-subnav__item module-subnav__item--active">钱包</div>
    </div>

    <article class="wallet-hero">
      <div class="wallet-balance-panel">
        <span>Polymarket 总资产</span>
        <strong>{{ totalBalance }}</strong>
        <em>USD</em>
        <p>{{ totalWallets }} 个 Polygon / Polymarket 钱包。现金优先从 Polymarket CLOB 读取，持仓价值从 Data API 读取。</p>
      </div>

      <div class="wallet-hero__actions">
        <button type="button" class="wallet-danger-btn" @click="loadWallets">
          {{ isLoading ? '刷新中' : '刷新余额' }}
        </button>
        <button type="button" class="wallet-action-btn" :disabled="isCreating" @click="createWallet">
          {{ isCreating ? '创建中' : '创建钱包' }}
        </button>
        <button type="button" class="wallet-action-btn" @click="showImport = !showImport">导入钱包</button>
      </div>
    </article>

    <article v-if="createdSecret" class="wallet-secret-card">
      <div>
        <strong>新钱包 owner 私钥</strong>
        <p>{{ createdSecret.warning }}</p>
      </div>
      <button type="button" @click="copyAddress(createdSecret.privateKey)">
        {{ maskAddress(createdSecret.privateKey) }}
      </button>
    </article>

    <section class="wallet-content-grid">
    <div v-if="bridgeDeposit.open" class="task-modal-backdrop" @click.self="closeBridgeDeposit">
      <div class="task-modal wallet-bridge-modal">
        <div class="task-modal-head">
          <div>
            <p class="eyebrow">Bridge Deposit</p>
            <h2>一键充值</h2>
          </div>
          <button type="button" class="task-icon-btn" @click="closeBridgeDeposit">×</button>
        </div>

        <div class="wallet-modal-body">
          <p class="modal-desc">
            选择 Token 和来源链后，复制对应充值地址转账。Bridge 会自动换成 pUSD 并入账到当前 Polymarket 钱包。
          </p>

          <div v-if="bridgeDeposit.loading" class="bridge-loading">正在生成充值地址...</div>
          <p v-else-if="bridgeDeposit.error" class="task-error">{{ bridgeDeposit.error }}</p>
          <template v-else-if="bridgeDeposit.data">
            <div class="bridge-picker-grid">
              <label class="wallet-field">
                <span>Tokens</span>
                <select :value="bridgeDeposit.selectedToken" @change="selectBridgeToken($event.target.value)">
                  <option v-for="symbol in bridgeTokenOptions" :key="symbol" :value="symbol">{{ symbol }}</option>
                </select>
              </label>

              <label class="wallet-field">
                <span>Chains</span>
                <select v-model="bridgeDeposit.selectedAssetKey">
                  <option v-for="asset in bridgeChainOptions" :key="bridgeAssetKey(asset)" :value="bridgeAssetKey(asset)">
                    {{ bridgeChainLabel(asset) }}
                  </option>
                </select>
              </label>
            </div>

            <div class="bridge-transfer-card">
              <div class="bridge-transfer-card__meta">
                <strong>{{ selectedBridgeAsset?.token?.symbol || '-' }} / {{ selectedBridgeAsset?.chainName || '-' }}</strong>
                <span>Min ${{ selectedBridgeAsset?.minCheckoutUsd ?? '-' }}</span>
              </div>
              <img v-if="bridgeQrUrl" class="bridge-qr" :src="bridgeQrUrl" alt="Bridge deposit QR" />
              <div class="bridge-address-box">
                <span>{{ selectedBridgeAddress || '当前链暂未返回充值地址' }}</span>
                <button type="button" :disabled="!selectedBridgeAddress" @click="copyAddress(selectedBridgeAddress)">复制地址</button>
              </div>
            </div>

            <div class="bridge-wallet-line">
              <span>入账钱包</span>
              <button type="button" @click="copyAddress(bridgeDeposit.data.polymarketWallet)">
                {{ maskAddress(bridgeDeposit.data.polymarketWallet) }}
              </button>
            </div>

            <p class="bridge-note">
              请确认选择的 Token 和来源链一致。低于最低充值金额或发送不支持资产，可能无法自动处理。
            </p>

            <div class="bridge-status-panel">
              <div class="bridge-status-panel__head">
                <strong>充值状态</strong>
                <button type="button" :disabled="bridgeDeposit.statusLoading || !selectedBridgeAddress" @click="refreshBridgeStatus">
                  {{ bridgeDeposit.statusLoading ? '查询中' : '刷新状态' }}
                </button>
              </div>
              <p v-if="bridgeDeposit.statusError" class="task-error">{{ bridgeDeposit.statusError }}</p>
              <div v-else-if="bridgeDeposit.statusData?.transactions?.length" class="bridge-status-list">
                <div v-for="(tx, index) in bridgeDeposit.statusData.transactions.slice(0, 4)" :key="tx.txHash || index" class="bridge-status-row">
                  <span>{{ tx.status || 'UNKNOWN' }}</span>
                  <small>{{ tx.fromAmountBaseUnit || '-' }}</small>
                </div>
              </div>
              <p v-else class="bridge-empty-status">暂无充值记录。</p>
            </div>
          </template>
        </div>

        <div class="task-modal-actions">
          <a class="task-btn" href="https://docs.polymarket.com/trading/bridge/deposit" target="_blank" rel="noreferrer">
            支持资产说明
          </a>
          <button type="button" class="task-btn task-btn--primary" @click="closeBridgeDeposit">完成</button>
        </div>
      </div>
    </div>

    <div v-if="showImport" class="task-modal-backdrop" @click.self="showImport = false">
      <div class="task-modal">
        <div class="task-modal-head">
          <div>
            <p class="eyebrow">Import</p>
            <h2>导入钱包</h2>
          </div>
          <button type="button" class="task-icon-btn" @click="showImport = false">×</button>
        </div>

        <div class="wallet-modal-body">
          <p class="modal-desc">输入 owner 私钥时会自动推导 Polymarket Deposit / Proxy 钱包地址；也可以只导入 Polymarket 地址用于查看真实余额。</p>

          <label class="wallet-field">
            <span>钱包名称</span>
            <input v-model="importForm.name" type="text" placeholder="例如 W1" />
          </label>

          <label class="wallet-field">
            <span>私钥或 Polymarket 钱包地址</span>
            <textarea v-model="importForm.secret" rows="4" placeholder="粘贴私钥即可自动识别 Polymarket 钱包；地址导入为只读钱包"></textarea>
          </label>

          <label class="wallet-field">
            <span>Polymarket Deposit / Proxy 钱包地址 (可选)</span>
            <input v-model="importForm.polymarketWallet" type="text" placeholder="可留空；后端会自动推导" />
          </label>

          <p v-if="importError" class="task-error" style="margin-top: 12px;">{{ importError }}</p>
        </div>

        <div class="task-modal-actions">
          <button type="button" class="task-btn" @click="showImport = false">取消</button>
          <button type="button" class="task-btn task-btn--primary" @click="importWallet">导入钱包</button>
        </div>
      </div>
    </div>

      <article class="wallet-table-card">
        <div class="wallet-table-toolbar">
          <div class="wallet-search">
            <span>⌕</span>
            <input type="text" placeholder="搜索..." />
          </div>
        </div>

        <div class="wallet-table-head">
          <span>钱包</span>
          <span>现金 pUSD</span>
          <span>持仓价值</span>
          <span>快捷操作</span>
          <span></span>
        </div>

        <div class="wallet-list">
          <div v-if="!wallets.length" class="wallet-empty-row">
            {{ isLoading ? '正在读取钱包...' : '暂无钱包，创建或导入一个开始。' }}
          </div>

          <div v-for="wallet in wallets" :key="wallet.id" class="wallet-row">
            <div class="wallet-identity">
              <span class="wallet-avatar">{{ wallet.name.slice(0, 2).toUpperCase() }}</span>
              <div>
                <div class="wallet-name-row">
                  <template v-if="editingId === wallet.id">
                    <div class="inline-editor">
                      <input
                        v-model="editingName"
                        class="inline-editor__input"
                        @keyup.enter="saveEditName(wallet)"
                        @keyup.esc="cancelEditName"
                        autofocus
                      />
                      <button class="inline-editor__btn inline-editor__btn--confirm" @click="saveEditName(wallet)">
                        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"></polyline></svg>
                      </button>
                      <button class="inline-editor__btn inline-editor__btn--cancel" @click="cancelEditName">
                        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"></line><line x1="6" y1="6" x2="18" y2="18"></line></svg>
                      </button>
                    </div>
                  </template>
                  <template v-else>
                    <strong>{{ wallet.name }}</strong>
                    <button type="button" class="wallet-icon-btn" @click="startEditName(wallet)">✎</button>
                  </template>
                </div>
                <div class="wallet-addr-row">
                  <span>{{ maskAddress(wallet.displayAddress) }}</span>
                  <button type="button" class="wallet-icon-btn" @click="copyAddress(wallet.displayAddress)">⧉</button>
                  <button type="button" class="wallet-icon-btn" title="导出私钥" @click="exportPrivateKey(wallet)">🔑</button>
                </div>
                <!-- Info line removed -->
              </div>
            </div>
            <span class="balance-chip">$ {{ wallet.pUsdBalance }}</span>
            <span class="balance-chip">$ {{ wallet.positionValue || '0.00' }}</span>
            <div class="wallet-link-group">
              <button type="button" class="wallet-link-btn wallet-deposit-btn" @click="openBridgeDeposit(wallet)">
                一键充值
              </button>
              <a :href="polygonUrl(wallet.displayAddress)" target="_blank" rel="noreferrer">Polygon</a>
              <a :href="polymarketUrl(wallet.displayAddress)" target="_blank" rel="noreferrer">Polymarket</a>
            </div>
            <button type="button" class="wallet-more-btn" @click="openRemoveModal(wallet.id)">移除</button>
          </div>
        </div>
      </article>
    </section>

    <ConfirmModal
      :open="modal.open"
      :title="modal.title"
      :description="modal.description"
      :show-input="modal.showInput"
      v-model:input-value="modal.inputValue"
      :confirm-text="modal.confirmText"
      :danger="modal.danger"
      @close="modal.open = false"
      @confirm="modal.onConfirm"
    />

    <transition name="toast-fade">
      <div v-if="toast" class="settings-toast">{{ toast }}</div>
    </transition>
  </section>
</template>

<style scoped>


.wallet-modal-body {
  padding: 24px;
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.modal-desc {
  font-size: 13px;
  color: var(--muted);
  line-height: 1.5;
  margin-bottom: 8px;
}

.task-error {
  color: var(--danger);
  font-size: 12px;
}

.inline-editor {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
}

.inline-editor__input {
  flex: 0 0 160px;
  height: 32px;
  padding: 0 10px;
  background: rgba(4, 6, 10, 0.92);
  border: 1px solid var(--border);
  border-radius: 8px;
  color: #fff;
  font-size: 13px;
  outline: none;
}

.inline-editor__btn {
  width: 32px;
  height: 32px;
  display: flex;
  align-items: center;
  justify-content: center;
  border-radius: 8px;
  cursor: pointer;
  transition: all 0.2s;
  border: none;
}

.inline-editor__btn--confirm {
  background: #fff;
  color: #000;
}

.inline-editor__btn--confirm:hover {
  background: #f0f0f0;
}

.inline-editor__btn--cancel {
  background: rgba(255, 255, 255, 0.08);
  color: var(--text-dim);
}

.inline-editor__btn--cancel:hover {
  background: rgba(255, 255, 255, 0.12);
  color: #fff;
}
</style>
