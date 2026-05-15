<!-- 顶部主导航组件，处理 Telegram 登录入口、主题切换和用户菜单。 -->
<script setup>
import { computed, ref } from 'vue'
import { RouterLink, useRoute } from 'vue-router'
import { navItems } from '../data/consoleData'
import { uiState, toggleLocale, toggleTheme, t } from '../utils/i18n'

const route = useRoute()

const activePath = computed(() => route.path)

// ── Auth state ──
const tgUser = ref(null)
const isLoggedIn = computed(() => !!tgUser.value)
const isMenuOpen = ref(false)
const isSettingsOpen = ref(false)
const isNotificationsOpen = ref(false)

function refreshUser() {
  tgUser.value = JSON.parse(localStorage.getItem('folo_user') || 'null')
}

import { onMounted, onUnmounted } from 'vue'
onMounted(() => {
  refreshUser()
  window.addEventListener('storage', (e) => {
    if (e.key === 'folo_user' || e.key === 'folo_token') refreshUser()
  })
  window.addEventListener('tg-login', (e) => {
    if (e.detail) {
      tgUser.value = {
        id: e.detail.userId,
        username: e.detail.username,
        avatarUrl: e.detail.avatarUrl,
        email: e.detail.email,
        referralCode: e.detail.referralCode,
        isAdmin: e.detail.isAdmin
      }
    } else {
      refreshUser()
    }
  })
  window.addEventListener('tg-logout', () => {
    tgUser.value = null
  })
  window.addEventListener('click', closeAllDropdowns)
})

onUnmounted(() => {
  window.removeEventListener('click', closeAllDropdowns)
})

function toggleMenu(e) {
  if (e) e.stopPropagation()
  isMenuOpen.value = !isMenuOpen.value
  if (isMenuOpen.value) {
    isSettingsOpen.value = false
    isNotificationsOpen.value = false
  }
}

function toggleSettings(e) {
  if (e) e.stopPropagation()
  isSettingsOpen.value = !isSettingsOpen.value
  if (isSettingsOpen.value) {
    isMenuOpen.value = false
    isNotificationsOpen.value = false
  }
}

function toggleNotifications(e) {
  if (e) e.stopPropagation()
  isNotificationsOpen.value = !isNotificationsOpen.value
  if (isNotificationsOpen.value) {
    isMenuOpen.value = false
    isSettingsOpen.value = false
  }
}

function closeAllDropdowns() {
  isMenuOpen.value = false
  isSettingsOpen.value = false
  isNotificationsOpen.value = false
}

const avatarUrl = computed(() => tgUser.value?.avatarUrl || '/tg_avatar_placeholder.png')

function isActive(item) {
  const path = item.to
  if (item.activePrefixes?.some((prefix) => activePath.value === prefix || activePath.value.startsWith(`${prefix}/`))) {
    return true
  }
  if (path === '/') {
    return activePath.value === '/'
  }
  return activePath.value === path || activePath.value.startsWith(`${path}/`)
}

function openAuthModal() {
  window.dispatchEvent(
    new CustomEvent('folo-open-auth-modal', {
      detail: {
        title: '连接你的账户',
        description: '支持 Telegram、Phantom 与 MetaMask 登录。',
      },
    }),
  )
}

function logout() {
  const msg = uiState.locale === 'zh' ? '确定要退出登录吗？' : 'Are you sure you want to sign out?'
  if (!window.confirm(msg)) return

  tgUser.value = null
  localStorage.removeItem('folo_token')
  localStorage.removeItem('folo_user')
  window.dispatchEvent(new CustomEvent('tg-logout'))
  window.location.href = '/'
}
</script>

<template>
  <header class="app-topbar">
    <RouterLink to="/dashboard" class="brand-link">
      <img src="/folo2.png" class="brand-logo-img" alt="logo" />
      <span class="brand-copy">
        <strong>Folo</strong>
      </span>
    </RouterLink>

    <nav class="nav-menu" aria-label="Primary">
      <RouterLink
        v-for="item in navItems"
        :key="item.to"
        :to="item.to"
        class="nav-link"
        :class="{ 'nav-link--active': isActive(item) }"
      >
        <span>{{ t(item.label) }}</span>
      </RouterLink>
    </nav>

    <div v-if="isLoggedIn" class="topbar-end">
      <div class="topbar-quick-actions">
        <!-- Favorites -->
        <RouterLink to="/addresses" class="quick-action-btn" :title="t({ zh: '收藏地址', en: 'Favorites' })">
          <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"></polygon></svg>
        </RouterLink>

        <!-- Notifications -->
        <div class="quick-action-dropdown-wrapper">
          <button class="quick-action-btn" @click.stop="toggleNotifications" :title="t({ zh: '通知', en: 'Notifications' })">
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18 8A6 6 0 0 0 6 8c0 7-3 9-3 9h18s-3-2-3-9"></path><path d="M13.73 21a2 2 0 0 1-3.46 0"></path></svg>
          </button>
          <div v-if="isNotificationsOpen" class="quick-dropdown notification-dropdown" @click.stop>
            <div class="dropdown-header">{{ t({ zh: '近期通知', en: 'Notifications' }) }}</div>
            <div class="dropdown-empty">{{ t({ zh: '暂无新消息', en: 'No new messages' }) }}</div>
          </div>
        </div>

        <!-- Settings (Theme/Language) -->
        <div class="quick-action-dropdown-wrapper">
          <button class="quick-action-btn" :class="{ 'quick-action-btn--active': isSettingsOpen }" @click.stop="toggleSettings" :title="t({ zh: '设置', en: 'Settings' })">
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"></circle><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"></path></svg>
          </button>
          <div v-if="isSettingsOpen" class="quick-dropdown settings-dropdown" @click.stop>
            <div class="dropdown-header">{{ t({ zh: '个性化设置', en: 'Settings' }) }}</div>
            <div class="user-action-item" @click="toggleTheme(); isSettingsOpen = false">
              <span class="action-icon">{{ uiState.theme === 'dark' ? '🌙' : '☀️' }}</span>
              <span class="action-text">{{ t({ zh: '主题模式', en: 'Theme' }) }}: {{ t(uiState.theme === 'dark' ? { zh: '深色', en: 'Dark' } : { zh: '浅色', en: 'Light' }) }}</span>
            </div>
            <div class="user-action-item" @click="toggleLocale(); isSettingsOpen = false">
              <span class="action-icon">🌐</span>
              <span class="action-text">{{ t({ zh: '语言选择', en: 'Language' }) }}: {{ uiState.locale === 'zh' ? '中文' : 'English' }}</span>
            </div>
          </div>
        </div>
      </div>

      <div class="sidebar-footer">
        <div class="sidebar-user" @click.stop="toggleMenu" style="cursor: pointer;">
          <img :src="avatarUrl" class="sidebar-user__avatar-img" alt="avatar" />
          <div class="sidebar-user__info">
            <strong>{{ tgUser.username || tgUser.email || 'User' }}</strong>
            <small v-if="tgUser.isAdmin">管理员</small>
          </div>
          <span class="sidebar-user__chevron" :class="{ 'sidebar-user__chevron--open': isMenuOpen }">↕</span>
        </div>

        <div v-if="isMenuOpen" class="user-action-list" @click.stop>
          <RouterLink to="/profile" class="user-action-item" @click="isMenuOpen = false">
            <span class="action-icon">📊</span>
            <span class="action-text">{{ t({ zh: '个人主页', en: 'Portfolio' }) }}</span>
          </RouterLink>
          <RouterLink to="/wallet" class="user-action-item" @click="isMenuOpen = false">
            <span class="action-icon">💰</span>
            <span class="action-text">{{ t({ zh: '快速充值', en: 'Quick Deposit' }) }}</span>
          </RouterLink>
          <a href="#" class="user-action-item" @click.prevent="">
            <span class="action-icon">📖</span>
            <span class="action-text">{{ t({ zh: '帮助文档', en: 'Docs' }) }}</span>
            <span class="action-external">↗</span>
          </a>
          <div class="user-action-divider"></div>
          <div class="user-action-item user-action-item--logout" @click="logout">
            <span class="action-icon">🚪</span>
            <span class="action-text">{{ t({ zh: '退出登录', en: 'Sign Out' }) }}</span>
          </div>
        </div>
      </div>
    </div>
    <button v-else class="sidebar-tg-btn" @click="openAuthModal">
      <span>连接</span>
    </button>

    <!-- Sidebar Wallet removed as per user request -->
  </header>
</template>

<style scoped>
.topbar-end {
  display: flex;
  align-items: center;
  gap: 12px;
  justify-self: end;
}

.sidebar-footer {
  position: relative;
  width: auto;
}

.sidebar-user {
  display: flex; align-items: center; gap: 8px;
  padding: 6px 10px; margin: 0; border-radius: 10px;
  background: var(--panel-2); border: 1px solid var(--border);
  cursor: pointer; transition: all 0.2s cubic-bezier(0.4, 0, 0.2, 1);
  min-width: 120px;
}
.sidebar-user:hover { background: var(--panel); border-color: var(--line-strong); }
.sidebar-user__avatar-img { width: 32px; height: 32px; border-radius: 50%; object-fit: cover; border: 1.5px solid var(--border); }
.sidebar-user__info { flex: 1; min-width: 0; }
.sidebar-user strong { display: block; font-size: 13px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; color: var(--text); }
.sidebar-user small { font-size: 11px; color: var(--muted); display: block; margin-top: 1px; }
.sidebar-user__chevron { font-size: 14px; color: var(--muted); transition: transform 0.2s; margin-left: 4px; }
.sidebar-user__chevron--open { transform: rotate(180deg); }

/* Permanent Action List */
.user-action-list {
  position: absolute;
  top: calc(100% + 8px);
  right: 0;
  z-index: 30;
  width: 220px;
  padding: 8px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--panel);
  box-shadow: 0 16px 32px rgba(0, 0, 0, 0.15);
}
.user-action-item {
  display: flex; align-items: center; gap: 10px;
  padding: 8px 12px; border-radius: 8px;
  font-size: 12px; color: var(--muted);
  cursor: pointer; transition: all 0.15s;
  text-decoration: none;
}
.user-action-item:hover {
  background: var(--panel-2);
  color: var(--text);
}
.action-icon { font-size: 14px; width: 18px; display: flex; align-items: center; justify-content: center; }
.action-text { flex: 1; }
.action-external { font-size: 11px; opacity: 0.5; }
.user-action-divider { height: 1px; background: rgba(255,255,255,0.06); margin: 6px 12px; }

.user-action-item--logout { color: #ff6b6b; opacity: 0.8; }
.user-action-item--logout:hover { background: rgba(255, 107, 107, 0.1); color: #ff8787; opacity: 1; }

/* Quick Actions Header */
.topbar-quick-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.quick-action-btn {
  width: 32px;
  height: 32px;
  display: flex;
  align-items: center;
  justify-content: center;
  border-radius: 8px;
  color: #9ca3af;
  background: rgba(255, 255, 255, 0.04);
  border: 1px solid rgba(255, 255, 255, 0.06);
  cursor: pointer;
  transition: all 0.2s;
  padding: 0;
}

.quick-action-btn .material-symbols-rounded {
  font-size: 18px;
}

.quick-action-btn:hover {
  background: rgba(255, 255, 255, 0.08);
  color: #fff;
  border-color: rgba(255, 255, 255, 0.1);
}

.quick-action-btn--active {
  background: rgba(255, 255, 255, 0.1);
  color: #fff;
  border-color: rgba(255, 255, 255, 0.15);
}

.quick-action-dropdown-wrapper {
  position: relative;
}

.quick-dropdown {
  position: absolute;
  top: calc(100% + 10px);
  right: 0;
  z-index: 50;
  width: 220px;
  padding: 8px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--panel);
  box-shadow: 0 20px 40px rgba(0, 0, 0, 0.35);
  animation: dropdownFade 0.2s cubic-bezier(0.4, 0, 0.2, 1);
}

@keyframes dropdownFade {
  from { opacity: 0; transform: translateY(-8px); }
  to { opacity: 1; transform: translateY(0); }
}

.dropdown-header {
  padding: 8px 12px;
  font-size: 11px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  color: #6b7280;
}

.dropdown-empty {
  padding: 20px 12px;
  text-align: center;
  font-size: 12px;
  color: #4b5563;
}

.sidebar-tg-btn {
  display: flex; align-items: center; justify-content: center; gap: 8px;
  justify-self: end;
  width: auto; margin: 0; padding: 10px 16px;
  border-radius: 10px; border: 1px solid rgba(56,163,224,0.3);
  background: rgba(56,163,224,0.1); color: #38a3e0;
  font-size: 13px; font-weight: 700; cursor: pointer; transition: all 0.15s;
}
.sidebar-tg-btn:hover:not(:disabled) { background: rgba(56,163,224,0.2); }
.sidebar-tg-btn:disabled { opacity: 0.6; cursor: wait; }
.sidebar-tg-btn__icon { font-size: 16px; }

@media (max-width: 760px) {
  .sidebar-footer,
  .sidebar-tg-btn {
    justify-self: stretch;
    width: 100%;
  }

  .user-action-list {
    left: 0;
    right: auto;
    width: 100%;
  }
}
</style>
