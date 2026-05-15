<script setup>
import { computed, watch } from 'vue'
import { RouterView, useRoute } from 'vue-router'
import AppNav from './components/AppNav.vue'
import AuthOptionsModal from './components/AuthOptionsModal.vue'

const route = useRoute()
const showNav = computed(() => !['/', '/login', '/admin'].includes(route.path))

watch(
  () => route.query.ref,
  (ref) => {
    const code = Array.isArray(ref) ? ref[0] : ref
    if (typeof code === 'string' && code.trim()) {
      localStorage.setItem('folo_ref_code', code.trim())
    }
  },
  { immediate: true },
)
</script>

<template>
  <div class="app-shell" :class="{ 'app-shell--no-nav': !showNav }">
    <AppNav v-if="showNav" />
    <div v-if="showNav" class="app-content-wrapper">
      <main class="app-main">
        <RouterView />
      </main>
    </div>
    <main v-else class="app-main-full">
      <RouterView />
    </main>
    <AuthOptionsModal />
  </div>
</template>

<style>
.app-content-wrapper {
  width: 100%;
  margin: 0;
  padding: 0;
}

.app-main {
  min-width: 0;
  width: 100%;
}

.app-main-full {
  width: 100%;
}

@media (max-width: 1024px) {
  .app-content-wrapper {
    padding: 0;
  }
}
</style>
