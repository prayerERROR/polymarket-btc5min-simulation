<!-- 指标卡片组件，用于首页和后台概览展示关键数字。 -->
<script setup>
defineProps({
  title: {
    type: String,
    required: true,
  },
  value: {
    type: String,
    required: true,
  },
  meta: {
    type: String,
    default: '',
  },
  tone: {
    type: String,
    default: 'default',
  },
})
</script>

<template>
  <article class="metric-card" :class="`metric-card--${tone}`">
    <span class="metric-card__title">{{ title }}</span>
    <strong class="metric-card__value">{{ value }}</strong>
    <p v-if="meta" class="metric-card__meta">{{ meta }}</p>
  </article>
</template>
