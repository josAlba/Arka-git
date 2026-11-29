import { create } from 'zustand';
import type { HistoryFilterDto } from '@shared/contract';

export type RepoView = 'graph' | 'changes' | 'activity';

export interface Toast {
  id: number;
  kind: 'info' | 'success' | 'error';
  title: string;
  message?: string;
}

interface RepoState {
  view: RepoView;
  filter: HistoryFilterDto;
  selectedCommit: string | null;
  tick: number; // invalida queries al cambiar el repo
}

interface AppState {
  openRepos: string[];
  active: string | 'projects' | 'settings';
  repos: Record<string, RepoState>;
  toasts: Toast[];
  aiWizardOpen: boolean;
  openRepo(path: string): void;
  closeRepo(path: string): void;
  setActive(a: AppState['active']): void;
  setView(path: string, view: RepoView): void;
  setFilter(path: string, filter: HistoryFilterDto): void;
  selectCommit(path: string, hash: string | null): void;
  refresh(path: string): void;
  toast(t: Omit<Toast, 'id'>): void;
  dismiss(id: number): void;
  setAiWizard(open: boolean): void;
}

const initialRepo = (): RepoState => ({ view: 'graph', filter: {}, selectedCommit: null, tick: 0 });
let toastId = 0;
const saved = (() => {
  try {
    return JSON.parse(localStorage.getItem('arka.tabs') ?? '[]') as string[];
  } catch {
    return [];
  }
})();

const persist = (repos: string[]) => localStorage.setItem('arka.tabs', JSON.stringify(repos));

export const useApp = create<AppState>((set, get) => ({
  openRepos: saved,
  active: 'projects',
  repos: Object.fromEntries(saved.map((p) => [p, initialRepo()])),
  toasts: [],
  aiWizardOpen: false,
  openRepo: (path) =>
    set((s) => {
      const openRepos = s.openRepos.includes(path) ? s.openRepos : [...s.openRepos, path];
      persist(openRepos);
      return { openRepos, active: path, repos: s.repos[path] ? s.repos : { ...s.repos, [path]: initialRepo() } };
    }),
  closeRepo: (path) =>
    set((s) => {
      const openRepos = s.openRepos.filter((p) => p !== path);
      persist(openRepos);
      return { openRepos, active: s.active === path ? (openRepos.at(-1) ?? 'projects') : s.active };
    }),
  setActive: (active) => set({ active }),
  setView: (path, view) => set((s) => ({ repos: { ...s.repos, [path]: { ...s.repos[path]!, view } } })),
  setFilter: (path, filter) => set((s) => ({ repos: { ...s.repos, [path]: { ...s.repos[path]!, filter } } })),
  selectCommit: (path, hash) => set((s) => ({ repos: { ...s.repos, [path]: { ...s.repos[path]!, selectedCommit: hash } } })),
  refresh: (path) => set((s) => ({ repos: { ...s.repos, [path]: { ...s.repos[path]!, tick: (s.repos[path]?.tick ?? 0) + 1 } } })),
  toast: (t) => {
    const id = ++toastId;
    set((s) => ({ toasts: [...s.toasts, { ...t, id }] }));
    setTimeout(() => get().dismiss(id), t.kind === 'error' ? 8000 : 4000);
  },
  dismiss: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),
  setAiWizard: (aiWizardOpen) => set({ aiWizardOpen }),
}));

/** Muestra un error de la capa de aplicación como toast. */
export function reportError(e: unknown, title = 'Algo ha fallado') {
  const message = e instanceof Error ? e.message : String(e);
  useApp.getState().toast({ kind: 'error', title, message });
}
