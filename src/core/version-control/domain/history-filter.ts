import { Result } from '../../shared/domain/result';

export interface HistoryFilterProps {
  text?: string;
  author?: string;
  branches?: string[];
  since?: string; // YYYY-MM-DD
  until?: string; // YYYY-MM-DD
  path?: string;
  hash?: string;
  merges?: 'all' | 'only' | 'exclude';
}

export type FilterKey = keyof HistoryFilterProps;
const DAY = /^\d{4}-\d{2}-\d{2}$/;

export class HistoryFilter {
  private constructor(private readonly props: Required<Pick<HistoryFilterProps, 'branches' | 'merges'>> & HistoryFilterProps) {}

  static create(input: HistoryFilterProps): Result<HistoryFilter> {
    const clean = (s?: string) => (s && s.trim() ? s.trim() : undefined);
    const props = {
      text: clean(input.text),
      author: clean(input.author),
      branches: (input.branches ?? []).map((b) => b.trim()).filter(Boolean),
      since: clean(input.since),
      until: clean(input.until),
      path: clean(input.path),
      hash: clean(input.hash),
      merges: input.merges ?? 'all',
    };
    for (const d of [props.since, props.until]) {
      if (d && !DAY.test(d)) return Result.error('filter.invalid-date', `Fecha no válida: ${d} (usa AAAA-MM-DD)`);
    }
    if (props.since && props.until && props.since > props.until) {
      return Result.error('filter.invalid-range', 'La fecha "desde" no puede ser posterior a "hasta"');
    }
    return Result.ok(new HistoryFilter(props));
  }

  get isEmpty(): boolean {
    const p = this.props;
    return !p.text && !p.author && p.branches.length === 0 && !p.since && !p.until && !p.path && !p.hash && p.merges === 'all';
  }

  get value(): Readonly<HistoryFilterProps> {
    return this.props;
  }

  chips(): { key: FilterKey; label: string }[] {
    const p = this.props;
    const chips: { key: FilterKey; label: string }[] = [];
    if (p.text) chips.push({ key: 'text', label: `Mensaje: ${p.text}` });
    if (p.author) chips.push({ key: 'author', label: `Autor: ${p.author}` });
    if (p.branches.length) chips.push({ key: 'branches', label: `Rama: ${p.branches.join(', ')}` });
    if (p.since) chips.push({ key: 'since', label: `Desde: ${p.since}` });
    if (p.until) chips.push({ key: 'until', label: `Hasta: ${p.until}` });
    if (p.path) chips.push({ key: 'path', label: `Ruta: ${p.path}` });
    if (p.hash) chips.push({ key: 'hash', label: `Hash: ${p.hash}` });
    if (p.merges === 'only') chips.push({ key: 'merges', label: 'Solo merges' });
    if (p.merges === 'exclude') chips.push({ key: 'merges', label: 'Sin merges' });
    return chips;
  }

  withDay(day: string): HistoryFilter {
    return new HistoryFilter({ ...this.props, since: day, until: day });
  }

  without(key: FilterKey): HistoryFilter {
    const next: HistoryFilterProps = { ...this.props };
    delete next[key];
    return new HistoryFilter({ ...next, branches: key === 'branches' ? [] : this.props.branches, merges: key === 'merges' ? 'all' : this.props.merges });
  }

  toJSON(): HistoryFilterProps {
    return Object.fromEntries(Object.entries(this.props).filter(([, v]) => v !== undefined)) as HistoryFilterProps;
  }
}
