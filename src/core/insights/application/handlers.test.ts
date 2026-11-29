import { fixedClock } from '../../shared/application/clock';
import { FakeHistory } from '../../version-control/application/fakes';
import { ActivityQueryHandler } from './handlers';

describe('F-03 ActivityQueryHandler', () => {
  it('construye el calendario y el top de autores', async () => {
    const h = new FakeHistory();
    h.dates = [
      { date: '2026-11-28T10:00:00+01:00', authorName: 'Ana', authorEmail: 'ana@x.com' },
      { date: '2026-11-28T11:00:00+01:00', authorName: 'Ana', authorEmail: 'ANA@x.com' },
      { date: '2026-11-27T11:00:00+01:00', authorName: 'Luis', authorEmail: 'luis@y.com' },
    ];
    const r = await new ActivityQueryHandler(h, fixedClock('2026-11-29T12:00:00Z')).handle({ repo: '/r' });
    expect(r.ok).toBe(true);
    if (!r.ok) return;
    expect(r.value.total).toBe(3);
    expect(r.value.weeks).toHaveLength(53);
    expect(r.value.topAuthors[0]).toEqual({ name: 'Ana', email: 'ana@x.com', commits: 2 });
    expect(r.value.streaks.current).toBe(2);
  });
});
