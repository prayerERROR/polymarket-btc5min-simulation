<script setup>
import { computed, ref, onMounted } from 'vue'
import { useRoute } from 'vue-router'
import { t } from '../utils/i18n'

const route = useRoute()
const tgUser = ref(JSON.parse(localStorage.getItem('folo_user') || 'null'))

const pageType = computed(() => {
  const path = route.path
  if (path === '/dashboard' || path === '/home' || path === '/') return 'dashboard'
  if (path.includes('config')) return 'config'
  if (path.includes('tasks')) return 'tasks'
  return 'default'
})

// Mock data for demo
const stats = ref({
  totalAssets: '1,248.50',
  todayProfit: '+12.40',
  runningTasks: 3,
  walletAddr: '0x71C...4f9'
})

onMounted(() => {
  window.addEventListener('storage', () => {
    tgUser.value = JSON.parse(localStorage.getItem('folo_user') || 'null')
  })
})
</script>

<template>
  <aside class="sidebar-info">
    <!-- DASHBOARD SIDEBAR -->
    <template v-if="pageType === 'dashboard'">
      <div class="sidebar-card">
        <div class="user-brief">
          <img :src="tgUser?.avatarUrl || '/tg_avatar_placeholder.png'" class="brief-avatar" />
          <div class="brief-info">
            <span class="brief-name">{{ tgUser?.username || 'User' }}</span>
            <span class="brief-status">Online</span>
          </div>
        </div>
        <div class="brief-divider"></div>
        <div class="brief-stat-item">
          <label>当前钱包</label>
          <div class="stat-value-row">
            <code>{{ stats.walletAddr }}</code>
            <button class="icon-btn-small">📋</button>
          </div>
        </div>
      </div>

      <div class="sidebar-card">
        <div class="sidebar-card__header">资产概览</div>
        <div class="stat-grid">
          <div class="stat-box">
            <label>总资产 (USDC)</label>
            <div class="value primary">${{ stats.totalAssets }}</div>
          </div>
          <div class="stat-box">
            <label>今日盈亏</label>
            <div class="value success">{{ stats.todayProfit }}</div>
          </div>
          <div class="stat-box">
            <label>运行中任务</label>
            <div class="value">{{ stats.runningTasks }}</div>
          </div>
        </div>
      </div>

      <div class="sidebar-actions">
        <button class="action-btn-primary">快速充值</button>
        <button class="action-btn-outline">提现申请</button>
        <button class="action-btn-outline">创建新任务</button>
      </div>
    </template>

    <!-- CONFIG SIDEBAR -->
    <template v-else-if="pageType === 'config'">
      <div class="sidebar-card">
        <div class="sidebar-card__header">配置步骤</div>
        <nav class="step-nav">
          <div class="step-item step-item--active">
            <span class="step-num">1</span>
            <span class="step-text">跟单目标</span>
          </div>
          <div class="step-item">
            <span class="step-num">2</span>
            <span class="step-text">跟单方向</span>
          </div>
          <div class="step-item">
            <span class="step-num">3</span>
            <span class="step-text">买入参数</span>
          </div>
          <div class="step-item">
            <span class="step-num">4</span>
            <span class="step-text">止盈止损</span>
          </div>
        </nav>
      </div>

      <div class="sidebar-card">
        <div class="sidebar-card__header">配置状态</div>
        <div class="status-badge status-badge--pending">草稿未保存</div>
      </div>

      <div class="sidebar-actions">
        <button class="action-btn-primary">立即保存</button>
        <button class="action-btn-outline">预览任务</button>
      </div>
    </template>

    <!-- TASKS SIDEBAR -->
    <template v-else-if="pageType === 'tasks'">
      <div class="sidebar-card">
        <div class="sidebar-card__header">任务筛选</div>
        <div class="filter-list">
          <button class="filter-item filter-item--active">全部任务</button>
          <button class="filter-item">运行中</button>
          <button class="filter-item">已停止</button>
          <div class="filter-divider"></div>
          <button class="filter-item">普通模式</button>
          <button class="filter-item">PRO 模式</button>
        </div>
      </div>

      <div class="sidebar-card">
        <div class="sidebar-card__header">任务统计</div>
        <div class="stat-row">
          <span>总任务</span>
          <strong>12</strong>
        </div>
        <div class="stat-row">
          <span>正在运行</span>
          <strong class="success">5</strong>
        </div>
        <div class="stat-row">
          <span>PRO 任务</span>
          <strong>2</strong>
        </div>
      </div>

      <div class="sidebar-actions">
        <button class="action-btn-danger">批量停止</button>
        <button class="action-btn-outline">批量删除</button>
      </div>
    </template>
  </aside>
</template>

<style scoped>
.sidebar-info {
  display: flex;
  flex-direction: column;
  gap: 20px;
}

.sidebar-card {
  background: var(--panel);
  border: 1px solid var(--border);
  border-radius: 16px;
  padding: 20px;
}

.sidebar-card__header {
  font-size: 13px;
  font-weight: 700;
  color: #9ca3af;
  margin-bottom: 16px;
  text-transform: uppercase;
  letter-spacing: 0.05em;
}

/* User Brief */
.user-brief {
  display: flex;
  align-items: center;
  gap: 12px;
}
.brief-avatar {
  width: 44px;
  height: 44px;
  border-radius: 12px;
  border: 1px solid rgba(255,255,255,0.1);
}
.brief-name {
  display: block;
  font-size: 15px;
  font-weight: 700;
  color: #fff;
}
.brief-status {
  font-size: 11px;
  color: #10b981;
  display: flex;
  align-items: center;
  gap: 4px;
}
.brief-status::before {
  content: '';
  width: 6px;
  height: 6px;
  background: currentColor;
  border-radius: 50%;
}
.brief-divider {
  height: 1px;
  background: rgba(255,255,255,0.06);
  margin: 16px 0;
}

.brief-stat-item label {
  display: block;
  font-size: 12px;
  color: #6b7280;
  margin-bottom: 6px;
}
.stat-value-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  background: rgba(0,0,0,0.2);
  padding: 6px 10px;
  border-radius: 8px;
}
.stat-value-row code {
  font-family: monospace;
  font-size: 12px;
  color: #9ca3af;
}

/* Stats */
.stat-grid {
  display: grid;
  grid-template-columns: 1fr;
  gap: 16px;
}
.stat-box label {
  display: block;
  font-size: 12px;
  color: #6b7280;
  margin-bottom: 4px;
}
.stat-box .value {
  font-size: 20px;
  font-weight: 800;
  color: #fff;
}
.stat-box .value.primary { color: #38a3e0; }
.stat-box .value.success { color: #10b981; }

/* Actions */
.sidebar-actions {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.action-btn-primary {
  width: 100%;
  padding: 12px;
  border-radius: 12px;
  background: #38a3e0;
  color: #fff;
  font-weight: 700;
  cursor: pointer;
  transition: all 0.2s;
}
.action-btn-outline {
  width: 100%;
  padding: 12px;
  border-radius: 12px;
  background: rgba(255,255,255,0.04);
  border: 1px solid var(--border);
  color: #d1d5db;
  font-weight: 600;
  cursor: pointer;
}
.action-btn-danger {
  width: 100%;
  padding: 12px;
  border-radius: 12px;
  background: rgba(239, 68, 68, 0.1);
  border: 1px solid rgba(239, 68, 68, 0.2);
  color: #ef4444;
  font-weight: 700;
}

/* Step Nav */
.step-nav {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.step-item {
  display: flex;
  align-items: center;
  gap: 12px;
  color: #4b5563;
}
.step-item--active {
  color: #fff;
}
.step-num {
  width: 24px;
  height: 24px;
  display: flex;
  align-items: center;
  justify-content: center;
  border-radius: 50%;
  background: rgba(255,255,255,0.05);
  font-size: 11px;
  font-weight: 700;
}
.step-item--active .step-num {
  background: #38a3e0;
  color: #fff;
}

/* Filters */
.filter-list {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.filter-item {
  text-align: left;
  padding: 10px 12px;
  border-radius: 10px;
  font-size: 13px;
  color: #9ca3af;
  background: transparent;
  cursor: pointer;
}
.filter-item:hover {
  background: rgba(255,255,255,0.04);
  color: #fff;
}
.filter-item--active {
  background: rgba(56, 163, 224, 0.1);
  color: #38a3e0;
  font-weight: 700;
}
.filter-divider {
  height: 1px;
  background: rgba(255,255,255,0.06);
  margin: 8px 0;
}

.stat-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 8px 0;
  font-size: 13px;
  color: #9ca3af;
}
.stat-row strong { color: #fff; }
.stat-row strong.success { color: #10b981; }

.status-badge {
  display: inline-block;
  padding: 6px 12px;
  border-radius: 8px;
  font-size: 12px;
  font-weight: 700;
}
.status-badge--pending {
  background: rgba(245, 158, 11, 0.1);
  color: #f59e0b;
}

.icon-btn-small {
  background: transparent;
  padding: 2px;
  opacity: 0.5;
  cursor: pointer;
}
</style>
