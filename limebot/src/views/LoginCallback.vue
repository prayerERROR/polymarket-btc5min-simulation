<!-- Telegram 登录回调页，轮询后端完成登录并写入本地会话。 -->
<script setup>
import { ref, onMounted } from 'vue'
import { useRoute, useRouter } from 'vue-router'

const route = useRoute()
const router = useRouter()
const error = ref('')

onMounted(async () => {
  const token = route.query.token
  if (!token) {
    error.value = '无效的登录回调参数'
    return
  }

  try {
    const res = await fetch('/api/auth/telegram-login/complete', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ token })
    })
    const data = await res.json()
    if (res.ok && data.token) {
      localStorage.setItem('folo_token', data.token)
      localStorage.setItem('folo_user', JSON.stringify({
        id: data.userId,
        username: data.username,
        avatarUrl: data.avatarUrl,
        email: data.email,
        referralCode: data.referralCode,
        isAdmin: data.isAdmin
      }))
      window.dispatchEvent(new CustomEvent('tg-login', {
        detail: {
          userId: data.userId,
          username: data.username,
          avatarUrl: data.avatarUrl,
          email: data.email,
          referralCode: data.referralCode,
          isAdmin: data.isAdmin,
        },
      }))
      router.replace('/dashboard')
    } else {
      error.value = data.error || data.message || '登录验证失败'
    }
  } catch (err) {
    error.value = err.message || '网络错误'
  }
})
</script>

<template>
  <div style="display: flex; align-items: center; justify-content: center; min-height: 80vh; flex-direction: column; text-align: center;">
    <h2>正在验证登录信息...</h2>
    <p v-if="error" class="text-danger" style="margin-top: 1rem;">{{ error }}</p>
    <button v-if="error" class="btn-secondary" @click="router.replace('/')" style="margin-top: 2rem;">返回首页</button>
  </div>
</template>
