/** @author Yaseen (P3) */
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// Architecture doc Â§2: proxy /api (and the WebSocket at /api/ws) to the API on port 3000.
// In docker compose set VITE_API_TARGET=http://api:3000
const target = process.env.VITE_API_TARGET || 'http://localhost:3000';

export default defineConfig({
  plugins: [react()],
  server: {
    port: 5173,
    proxy: { '/api': { target, changeOrigin: true, ws: true } },
  },
  test: {
    globals: true,
    environment: 'jsdom',
    setupFiles: ['./tests/setup.js'],
    include: ['tests/**/*.test.{js,jsx}'],
  },
});
