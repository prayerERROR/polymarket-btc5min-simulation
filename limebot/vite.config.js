import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import { ViteImageOptimizer } from 'vite-plugin-image-optimizer'

export default defineConfig({
  plugins: [
    vue(),
    ViteImageOptimizer({
      png: {
        // oxipng 无损压缩，level 3 是速度/压缩率的最佳平衡
        oxipng: { level: 3 },
      },
      jpeg: { quality: 82 },
      jpg: { quality: 82 },
      webp: { lossless: false, quality: 82 },
      // 只压缩 public 目录里的图片
      includePublic: true,
    }),
  ],
  server: {
    allowedHosts: true,
    proxy: {
      '/api': {
        target: process.env.FOLLOW_API_BASE || 'http://127.0.0.1:8090',
        changeOrigin: true,
      },
    },
  },
  build: {
    // 启用 CSS 代码分割（每个异步 chunk 有独立 CSS）
    cssCodeSplit: true,
    // 减小 chunk 警告阈值提示
    chunkSizeWarningLimit: 500,
    rollupOptions: {
      output: {
        // 把 vue、vue-router 单独抽成 vendor chunk，利用浏览器缓存
        manualChunks(id) {
          if (id.includes('node_modules/vue') || id.includes('node_modules/vue-router')) {
            return 'vendor'
          }
        },
        // 资产文件按类型分目录，方便 Nginx 设置缓存策略
        assetFileNames: (assetInfo) => {
          const ext = assetInfo.name?.split('.').pop()
          if (/png|jpe?g|svg|gif|tiff|bmp|ico|webp/i.test(ext)) {
            return 'assets/img/[name]-[hash][extname]'
          }
          if (/woff2?|eot|ttf|otf/i.test(ext)) {
            return 'assets/fonts/[name]-[hash][extname]'
          }
          return 'assets/[name]-[hash][extname]'
        },
        chunkFileNames: 'assets/js/[name]-[hash].js',
        entryFileNames: 'assets/js/[name]-[hash].js',
      },
    },
    // Vite 8 默认使用 oxc 压缩（比 esbuild 更快），无需显式声明
    // sourcemap 关闭以减小产物体积
    sourcemap: false,
  },
})

