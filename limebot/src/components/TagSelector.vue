<!-- 标签多选组件，用于 PRO 市场类型选择。 -->
<script setup>
const props = defineProps({
  modelValue: {
    type: Array,
    default: () => [],
  },
  options: {
    type: Array,
    required: true,
  },
})

const emit = defineEmits(['update:modelValue'])

function toggleTag(tag) {
  const value = typeof tag === 'string' ? tag : tag.value

  if (value === '全部') {
    emit('update:modelValue', props.modelValue.includes('全部') ? [] : ['全部'])
    return
  }

  const current = new Set(props.modelValue.filter((item) => item !== '全部'))
  if (current.has(value)) {
    current.delete(value)
  } else {
    current.add(value)
  }

  emit('update:modelValue', [...current])
}

function optionValue(option) {
  return typeof option === 'string' ? option : option.value
}

function optionLabel(option) {
  return typeof option === 'string' ? option : option.label
}
</script>

<template>
  <div class="tag-selector">
    <button
      v-for="option in options"
      :key="optionValue(option)"
      type="button"
      class="tag-selector__chip"
      :class="{ 'tag-selector__chip--active': modelValue.includes(optionValue(option)) }"
      @click="toggleTag(option)"
    >
      {{ optionLabel(option) }}
    </button>
  </div>
</template>
