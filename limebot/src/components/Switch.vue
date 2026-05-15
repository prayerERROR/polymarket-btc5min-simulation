<!-- 现代开关组件，替代浏览器默认 checkbox。 -->
<script setup>
defineProps({
  modelValue: {
    type: Boolean,
    default: false,
  },
  ariaLabel: {
    type: String,
    default: '开关',
  },
})

const emit = defineEmits(['update:modelValue'])

function handleChange(event) {
  emit('update:modelValue', event.target.checked)
}
</script>

<template>
  <label class="modern-switch" :aria-label="ariaLabel">
    <input type="checkbox" :checked="modelValue" @change="handleChange" />
    <span></span>
  </label>
</template>
