import js from '@eslint/js';
import tseslint from 'typescript-eslint';
import reactHooks from 'eslint-plugin-react-hooks';
import globals from 'globals';

const layer = (files, patterns, message) => ({
  files,
  rules: { 'no-restricted-imports': ['error', { patterns: [{ group: patterns, message }] }] },
});

export default tseslint.config(
  { ignores: ['out/**', 'release/**', 'dist/**', 'coverage/**', 'node_modules/**'] },
  js.configs.recommended,
  ...tseslint.configs.recommended,
  { languageOptions: { globals: { ...globals.node, ...globals.browser } } },
  {
    files: ['src/renderer/**/*.{ts,tsx}'],
    plugins: { 'react-hooks': reactHooks },
    rules: { 'react-hooks/rules-of-hooks': 'error', 'react-hooks/exhaustive-deps': 'warn' },
  },
  // Validamos a propósito caracteres de control en nombres de ramas y rutas.
  { rules: { 'no-control-regex': 'off', '@typescript-eslint/no-unused-vars': ['error', { argsIgnorePattern: '^_', varsIgnorePattern: '^_' }] } },
  layer(['src/core/**/domain/**'], ['**/application/**', '**/infrastructure/**', 'node:*', 'electron', 'react'], 'El dominio es TypeScript puro (constitución III).'),
  layer(['src/core/**/application/**'], ['**/infrastructure/**', 'electron', 'react'], 'La aplicación depende de puertos, no de infraestructura (constitución V-D).'),
  layer(['src/renderer/**'], ['@core/*', '**/core/**', '**/main/**', 'electron', 'node:*'], 'El renderer solo importa @shared (contrato IPC).'),
);
