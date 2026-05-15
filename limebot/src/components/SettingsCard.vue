<!-- 配置卡片容器组件，统一配置页分组样式。 -->
<script setup>
import { computed } from 'vue'

const props = defineProps({
  title: {
    type: String,
    default: '',
  },
  label: {
    type: String,
    default: '',
  },
  description: {
    type: String,
    default: '',
  },
  compact: {
    type: Boolean,
    default: false,
  },
})

const displayTitle = computed(() => props.title || props.label)
</script>

<template>
  <article class="settings-card">
    <header class="settings-card__header">
      <h2>{{ displayTitle }}</h2>
      <p v-if="description && !compact">{{ description }}</p>
    </header>
    <div class="settings-card__rows">
      <slot />
    </div>
  </article>
</template>
