<!-- 配置项行组件，统一 label、说明、控件和错误提示布局。 -->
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
  error: {
    type: String,
    default: '',
  },
})

const displayTitle = computed(() => props.title || props.label)
</script>

<template>
  <div class="settings-row">
    <div class="settings-row__copy">
      <strong>{{ displayTitle }}</strong>
      <p v-if="description && !compact">{{ description }}</p>
    </div>
    <div class="settings-row__control">
      <slot />
      <span v-if="error" class="field-error">{{ error }}</span>
    </div>
  </div>
</template>
