import { RecentRepositories } from './recent-repositories';

const at = (d: number) => new Date(Date.UTC(2026, 0, d)).toISOString();

describe('F-01.5 RecentRepositories', () => {
  it('añade y ordena por último acceso', () => {
    const r = RecentRepositories.empty().touch('/a', 'a', at(1)).touch('/b', 'b', at(2));
    expect(r.list().map((x) => x.path)).toEqual(['/b', '/a']);
  });
  it('no duplica rutas: actualiza la fecha', () => {
    const r = RecentRepositories.empty().touch('/a', 'a', at(1)).touch('/b', 'b', at(2)).touch('/a', 'a', at(3));
    expect(r.list().map((x) => x.path)).toEqual(['/a', '/b']);
  });
  it('favoritos primero', () => {
    const r = RecentRepositories.empty().touch('/a', 'a', at(1)).touch('/b', 'b', at(2)).toggleFavorite('/a');
    expect(r.list().map((x) => x.path)).toEqual(['/a', '/b']);
    expect(r.list()[0]!.favorite).toBe(true);
  });
  it('máximo 20 no favoritos; los favoritos no se expulsan', () => {
    let r = RecentRepositories.empty().touch('/fav', 'fav', at(0)).toggleFavorite('/fav');
    for (let i = 1; i <= 25; i++) r = r.touch(`/r${i}`, `r${i}`, at(i));
    const list = r.list();
    expect(list.filter((x) => !x.favorite)).toHaveLength(20);
    expect(list.some((x) => x.path === '/fav')).toBe(true);
    expect(list.some((x) => x.path === '/r1')).toBe(false);
  });
  it('remove quita la entrada', () => {
    const r = RecentRepositories.empty().touch('/a', 'a', at(1)).remove('/a');
    expect(r.list()).toEqual([]);
  });
  it('se reconstruye desde un snapshot', () => {
    const snap = RecentRepositories.empty().touch('/a', 'a', at(1)).toSnapshot();
    expect(RecentRepositories.fromSnapshot(snap).list()).toHaveLength(1);
  });
});
