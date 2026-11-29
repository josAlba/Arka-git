import { resolve } from 'node:path';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  resolve: {
    alias: {
      '@core': resolve(__dirname, 'src/core'),
      '@shared': resolve(__dirname, 'src/shared'),
    },
  },
  test: {
    globals: true,
    include: ['src/**/*.test.{ts,tsx}', 'tests/**/*.test.ts'],
    environment: 'node',
    testTimeout: 20000,
    coverage: {
      provider: 'v8',
      include: ['src/core/**/*.ts', 'src/shared/**/*.ts', 'src/renderer/**/*.{ts,tsx}'],
      exclude: ['**/*.test.*', '**/index.ts', '**/fakes.ts', 'src/renderer/main.tsx'],
      thresholds: {
        'src/core/**/domain/**': { lines: 90 },
        'src/core/**/application/**': { lines: 90 },
      },
    },
  },
});
