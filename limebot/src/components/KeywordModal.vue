<!-- PRO 配置关键词弹窗，用于批量添加和删除过滤/包含关键词。 -->
<script setup>
import { ref, watch } from 'vue'

const props = defineProps({
  open: {
    type: Boolean,
    default: false,
  },
  title: {
    type: String,
    required: true,
  },
  description: {
    type: String,
    default: '',
  },
  modelValue: {
    type: Array,
    default: () => [],
  },
})

const emit = defineEmits(['update:modelValue', 'close', 'confirm'])

const draftTags = ref([])
const keywordInput = ref('')

watch(
  () => props.open,
  (open) => {
    if (open) {
      draftTags.value = [...props.modelValue]
      keywordInput.value = ''
    }
  },
)

function parseKeywords(value) {
  return value
    .split(/[\s,，;；]+/)
    .map((item) => item.trim())
    .filter(Boolean)
}

function addKeywords() {
  const next = new Set(draftTags.value)
  parseKeywords(keywordInput.value).forEach((tag) => next.add(tag))
  draftTags.value = [...next]
  keywordInput.value = ''
}

function removeKeyword(tag) {
  draftTags.value = draftTags.value.filter((item) => item !== tag)
}

function confirmKeywords() {
  emit('update:modelValue', draftTags.value)
  emit('confirm')
}
</script>

<template>
  <teleport to="body">
    <transition name="modal-fade">
      <div v-if="open" class="keyword-modal">
        <div class="keyword-modal__backdrop" @click="emit('close')"></div>
        <section class="keyword-modal__panel" role="dialog" aria-modal="true" :aria-label="title">
          <header class="keyword-modal__header">
            <div>
              <h2>{{ title }}</h2>
              <p v-if="description">{{ description }}</p>
            </div>
            <button type="button" class="keyword-modal__close" @click="emit('close')">关闭</button>
          </header>

          <div class="keyword-modal__tags">
            <span v-for="tag in draftTags" :key="tag" class="keyword-tag">
              {{ tag }}
              <button type="button" @click="removeKeyword(tag)">×</button>
            </span>
            <span v-if="!draftTags.length" class="keyword-empty">暂无关键词</span>
          </div>

          <label class="keyword-modal__input">
            <span>添加关键词</span>
            <textarea
              v-model="keywordInput"
              rows="4"
              placeholder="支持批量粘贴，用空格、逗号或换行分隔"
              @keydown.enter.prevent="addKeywords"
            ></textarea>
          </label>

          <footer class="keyword-modal__footer">
            <button type="button" class="settings-action-btn" @click="emit('close')">取消</button>
            <button type="button" class="settings-action-btn" @click="addKeywords">添加</button>
            <button type="button" class="settings-save-btn settings-save-btn--dirty" @click="confirmKeywords">
              确认
            </button>
          </footer>
        </section>
      </div>
    </transition>
  </teleport>
</template>
