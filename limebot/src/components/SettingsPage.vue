<!-- 配置页骨架组件，提供标题区、操作区和页面容器。 -->
<script setup>
import { computed, useSlots } from 'vue'

const slots = useSlots()
const hasTabs = computed(() => Boolean(slots.tabs))

defineProps({
  title: {
    type: String,
    default: '',
  },
  subtitle: {
    type: String,
    default: '',
  },
  badge: {
    type: String,
    default: '',
  },
  compact: {
    type: Boolean,
    default: false,
  },
})
</script>

<template>
  <section class="settings-page" :class="{ 'settings-page--compact': compact }">
    <div v-if="hasTabs" class="settings-page__tabs">
      <slot name="tabs" />
    </div>

    <header class="settings-page__header">
      <div class="settings-page__title-block">
        <div class="settings-title-line">
          <h1>{{ title }}</h1>
          <span v-if="badge" class="settings-badge">{{ badge }}</span>
        </div>
        <p v-if="subtitle && !compact">{{ subtitle }}</p>
      </div>

      <div class="settings-page__actions">
        <slot name="actions" />
      </div>
    </header>

    <slot />
  </section>
</template>
