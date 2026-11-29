import { Result } from '../../shared/domain/result';
import type { Handler } from '../../shared/application/bus';
import type { Clock } from '../../shared/application/clock';
import type { ActivityDto, QueryMap } from '../../../shared/contract';
import type { CommitHistoryReader } from '../../version-control/application/ports';
import { addDays, buildActivityCalendar, toDay } from '../domain/activity-calendar';

export class ActivityQueryHandler implements Handler<QueryMap['insights.activity']['payload'], ActivityDto> {
  constructor(
    private readonly history: Pick<CommitHistoryReader, 'commitDates'>,
    private readonly clock: Clock,
  ) {}

  async handle(p: QueryMap['insights.activity']['payload']): Promise<Result<ActivityDto>> {
    const end = p.end ?? toDay(this.clock.now());
    const since = addDays(end, -7 * 53);
    const dates = await this.history.commitDates(p.repo, { author: p.author, since });
    if (!dates.ok) return dates;
    const cal = buildActivityCalendar(dates.value.map((d) => d.date.slice(0, 10)), { end, weeks: 53 });
    const authors = new Map<string, { name: string; email: string; commits: number }>();
    for (const d of dates.value) {
      const k = d.authorEmail.toLowerCase();
      const a = authors.get(k) ?? { name: d.authorName, email: d.authorEmail, commits: 0 };
      a.commits++;
      authors.set(k, a);
    }
    const topAuthors = [...authors.values()].sort((a, b) => b.commits - a.commits).slice(0, 5);
    return Result.ok({ ...cal, topAuthors });
  }
}
