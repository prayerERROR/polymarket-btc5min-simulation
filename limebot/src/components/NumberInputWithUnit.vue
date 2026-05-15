<!-- 带单位的数字输入组件，统一配置页金额、比例和次数输入样式。 -->
<script setup>
defineProps({
  modelValue: {
    type: [String, Number],
    default: '',
  },
  unit: {
    type: String,
    required: true,
  },
  placeholder: {
    type: String,
    default: '',
  },
  inputmode: {
    type: String,
    default: 'decimal',
  },
})

const emit = defineEmits(['update:modelValue'])

function handleInput(event) {
  emit('update:modelValue', event.target.value)
}
</script>

<template>
  <div class="control-with-unit">
    <input
      class="settings-input"
      type="text"
      :value="modelValue"
      :placeholder="placeholder"
      :inputmode="inputmode"
      @input="handleInput"
    />
    <span>{{ unit }}</span>
  </div>
</template>
