<!-- 通用确认弹窗组件，支持文本输入和确认回调。 -->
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
  showInput: {
    type: Boolean,
    default: false,
  },
  inputValue: {
    type: String,
    default: '',
  },
  confirmText: {
    type: String,
    default: '确认',
  },
  cancelText: {
    type: String,
    default: '取消',
  },
  danger: {
    type: Boolean,
    default: false,
  },
})

const emit = defineEmits(['close', 'confirm', 'update:inputValue'])

const localInput = ref('')

watch(
  () => props.open,
  (val) => {
    if (val) {
      localInput.value = props.inputValue
    }
  },
)

function handleConfirm() {
  if (props.showInput) {
    emit('update:inputValue', localInput.value)
  }
  emit('confirm')
}
</script>

<template>
  <teleport to="body">
    <transition name="modal-fade">
      <div v-if="open" class="custom-modal">
        <div class="custom-modal__backdrop" @click="emit('close')"></div>
        <section class="custom-modal__panel" role="dialog" aria-modal="true">
          <button type="button" class="custom-modal__close-icon" @click="emit('close')">×</button>
          
          <header class="custom-modal__header">
            <h2>{{ title }}</h2>
            <p v-if="description">{{ description }}</p>
          </header>

          <div v-if="showInput" class="custom-modal__content">
            <input
              v-model="localInput"
              class="custom-modal__input"
              type="text"
              @keydown.enter="handleConfirm"
              autofocus
            />
          </div>

          <footer class="custom-modal__footer">
            <button type="button" class="custom-modal__btn custom-modal__btn--cancel" @click="emit('close')">
              {{ cancelText }}
            </button>
            <button
              type="button"
              class="custom-modal__btn"
              :class="danger ? 'custom-modal__btn--danger' : 'custom-modal__btn--confirm'"
              @click="handleConfirm"
            >
              {{ confirmText }}
            </button>
          </footer>
        </section>
      </div>
    </transition>
  </teleport>
</template>

<style scoped>
.custom-modal {
  position: fixed;
  inset: 0;
  z-index: 9999;
  display: grid;
  place-items: center;
  padding: 20px;
}

.custom-modal__backdrop {
  position: absolute;
  inset: 0;
  background: rgba(0, 0, 0, 0.7);
  backdrop-filter: blur(4px);
}

.custom-modal__panel {
  position: relative;
  width: 100%;
  max-width: 400px;
  background: #121418;
  border: 1px solid rgba(255, 255, 255, 0.1);
  border-radius: 16px;
  padding: 24px;
  box-shadow: 0 20px 40px rgba(0, 0, 0, 0.4);
}

.custom-modal__close-icon {
  position: absolute;
  top: 16px;
  right: 16px;
  width: 32px;
  height: 32px;
  border-radius: 8px;
  border: 1px solid rgba(255, 255, 255, 0.05);
  background: rgba(255, 255, 255, 0.03);
  color: #888;
  font-size: 20px;
  display: grid;
  place-items: center;
  cursor: pointer;
  transition: all 0.2s;
}

.custom-modal__close-icon:hover {
  background: rgba(255, 255, 255, 0.08);
  color: #fff;
}

.custom-modal__header h2 {
  font-size: 1.25rem;
  font-weight: 700;
  margin-bottom: 8px;
  color: var(--text);
}

.custom-modal__header p {
  font-size: 0.95rem;
  color: var(--muted);
  line-height: 1.5;
}

.custom-modal__content {
  margin-top: 20px;
}

.custom-modal__input {
  width: 100%;
  height: 44px;
  background: var(--input-bg);
  border: 1px solid var(--input-border);
  border-radius: 8px;
  padding: 0 12px;
  color: var(--input-text);
  font-size: 1rem;
  outline: none;
  transition: border-color 0.2s;
}

.custom-modal__input:focus {
  border-color: var(--primary);
}

.custom-modal__footer {
  margin-top: 32px;
  display: flex;
  justify-content: flex-end;
  gap: 12px;
}

.custom-modal__btn {
  height: 40px;
  padding: 0 20px;
  border-radius: 999px;
  font-size: 0.95rem;
  font-weight: 600;
  cursor: pointer;
  transition: all 0.2s;
  border: none;
}

.custom-modal__btn--cancel {
  background: rgba(255, 255, 255, 0.05);
  color: #aaa;
}

.custom-modal__btn--cancel:hover {
  background: rgba(255, 255, 255, 0.1);
  color: #fff;
}

.custom-modal__btn--confirm {
  background: var(--primary, #0066ff);
  color: #fff;
}

.custom-modal__btn--confirm:hover {
  filter: brightness(1.1);
}

.custom-modal__btn--danger {
  background: #ff4444;
  color: #fff;
}

.custom-modal__btn--danger:hover {
  filter: brightness(1.1);
}

.modal-fade-enter-active,
.modal-fade-leave-active {
  transition: opacity 0.25s ease;
}

.modal-fade-enter-from,
.modal-fade-leave-to {
  opacity: 0;
}

.modal-fade-enter-active .custom-modal__panel {
  transition: transform 0.25s cubic-bezier(0.34, 1.56, 0.64, 1);
}

.modal-fade-enter-from .custom-modal__panel {
  transform: scale(0.9) translateY(10px);
}
</style>
