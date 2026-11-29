export interface RecentRepository {
  path: string;
  name: string;
  lastOpenedAt: string;
  favorite: boolean;
}

export const MAX_RECENTS = 20;

/** Agregado inmutable con la lista de repos recientes. */
export class RecentRepositories {
  private constructor(private readonly items: RecentRepository[]) {}

  static empty(): RecentRepositories {
    return new RecentRepositories([]);
  }

  static fromSnapshot(items: RecentRepository[]): RecentRepositories {
    return new RecentRepositories(items.map((i) => ({ ...i }))).normalized();
  }

  touch(path: string, name: string, at: string): RecentRepositories {
    const existing = this.items.find((i) => i.path === path);
    const rest = this.items.filter((i) => i.path !== path);
    return new RecentRepositories([...rest, { path, name, lastOpenedAt: at, favorite: existing?.favorite ?? false }]).normalized();
  }

  toggleFavorite(path: string): RecentRepositories {
    return new RecentRepositories(this.items.map((i) => (i.path === path ? { ...i, favorite: !i.favorite } : i))).normalized();
  }

  remove(path: string): RecentRepositories {
    return new RecentRepositories(this.items.filter((i) => i.path !== path));
  }

  has(path: string): boolean {
    return this.items.some((i) => i.path === path);
  }

  list(): RecentRepository[] {
    return [...this.items];
  }

  toSnapshot(): RecentRepository[] {
    return this.list();
  }

  private normalized(): RecentRepositories {
    const sorted = [...this.items].sort(
      (a, b) => Number(b.favorite) - Number(a.favorite) || b.lastOpenedAt.localeCompare(a.lastOpenedAt),
    );
    const favorites = sorted.filter((i) => i.favorite);
    const others = sorted.filter((i) => !i.favorite).slice(0, MAX_RECENTS);
    return new RecentRepositories([...favorites, ...others]);
  }
}
