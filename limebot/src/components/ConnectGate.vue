<!-- 未登录拦截态，提示用户先连接账户再继续访问任务或钱包模块。 -->
<script setup>
const props = defineProps({
  title: {
    type: String,
    default: '连接钱包以继续',
  },
  description: {
    type: String,
    default: '连接 Telegram 或钱包后，即可继续访问当前模块。',
  },
})

function openAuthModal() {
  window.dispatchEvent(
    new CustomEvent('folo-open-auth-modal', {
      detail: {
        title: props.title,
        description: props.description,
      },
    }),
  )
}
</script>

<template>
  <section class="connect-gate">
    <div class="connect-gate__inner">
      <p>{{ title }}</p>
      <button type="button" @click="openAuthModal">登录</button>
    </div>
  </section>
</template>

<style scoped>
.connect-gate {
  min-height: calc(100vh - 58px);
  display: grid;
  place-items: center;
}

.connect-gate__inner {
  display: grid;
  justify-items: center;
  gap: 18px;
  color: var(--text);
}

.connect-gate__inner p {
  font-size: 26px;
  font-weight: 600;
}

.connect-gate__inner button {
  min-width: 112px;
  height: 48px;
  border: none;
  border-radius: 12px;
  background: #f5f5f5;
  color: #111;
  font-size: 18px;
  font-weight: 700;
  cursor: pointer;
}
</style>
