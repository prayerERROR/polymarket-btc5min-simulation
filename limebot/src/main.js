import { createApp } from 'vue'
import App from './App.vue'
import router from './router'
import './style.css'

const originalFetch = window.fetch;
window.fetch = async function(input, init = {}) {
  if (typeof input === 'string' && input.startsWith('/api/')) {
    const token = localStorage.getItem('folo_token');
    if (token) {
      init.headers = init.headers || {};
      init.headers['Authorization'] = `Bearer ${token}`;
    }
    const response = await originalFetch(input, init);
    if (response.status === 401) {
      localStorage.removeItem('folo_token');
      localStorage.removeItem('folo_user');
      if (window.location.pathname !== '/') {
        window.location.href = '/';
      }
    }
    return response;
  }
  return originalFetch(input, init);
};

createApp(App).use(router).mount('#app')
