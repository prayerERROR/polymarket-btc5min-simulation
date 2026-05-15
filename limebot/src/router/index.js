import { createRouter, createWebHistory } from 'vue-router'

const routes = [
  { path: '/', redirect: '/smart-money' },
  { path: '/home', name: 'home', component: () => import('../views/HomeView.vue') },
  { path: '/smart-money', name: 'smart-money', component: () => import('../views/SmartMoneyView.vue') },
  { path: '/auth/telegram/callback', name: 'login-callback', component: () => import('../views/LoginCallback.vue') },
  { path: '/dashboard', name: 'dashboard', component: () => import('../views/DashboardView.vue') },
  { path: '/profile', name: 'profile', component: () => import('../views/ProfileView.vue') },
  { path: '/wallet', name: 'wallet', component: () => import('../views/WalletView.vue') },
  { path: '/addresses', alias: '/address-book', name: 'addresses', component: () => import('../views/AddressBookView.vue') },
  { path: '/config', redirect: '/config/simple' },
  { path: '/config/simple', name: 'config-simple', component: () => import('../views/MinimalConfigView.vue') },
  { path: '/config/pro', name: 'config-pro', component: () => import('../views/ProConfigView.vue') },
  { path: '/settings', name: 'settings', component: () => import('../views/ConfigListView.vue') },
  { path: '/tasks', name: 'tasks', component: () => import('../views/GuideView.vue') },
  { path: '/referrals', name: 'referrals', component: () => import('../views/ReferralView.vue') },
  { path: '/admin', name: 'admin', component: () => import('../views/AdminView.vue') },
  { path: '/guide', redirect: '/tasks' },
  { path: '/:pathMatch(.*)*', redirect: '/' },
]

export default createRouter({
  history: createWebHistory(),
  routes,
  scrollBehavior() {
    return { top: 0, left: 0 }
  },
})
