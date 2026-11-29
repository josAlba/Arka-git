import type { ArkaApi } from '../shared/contract';

declare global {
  interface Window {
    arka: ArkaApi;
  }
}
export {};
