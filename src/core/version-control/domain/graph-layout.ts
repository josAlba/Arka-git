/** Servicio de dominio: asigna carriles a commits en orden topológico (hijo antes que padre). */
export interface GraphCommitInput {
  hash: string;
  parents: string[];
}

export interface GraphEdge {
  from: number; // carril en esta fila
  to: number; // carril en la fila siguiente
  kind: 'straight' | 'merge' | 'fork';
}

export interface GraphRowLayout {
  hash: string;
  lane: number;
  color: number;
  /** Número de carriles activos al entrar en la fila (para dibujar líneas que vienen de arriba). */
  lanesBefore: number;
  /** Carriles que llegan desde arriba a esta fila y convergen en el nodo. */
  incoming: number[];
  edges: GraphEdge[];
  width: number;
}

export const PALETTE_SIZE = 8;

export function layoutGraph(commits: GraphCommitInput[]): GraphRowLayout[] {
  const active: (string | null)[] = [];
  const rows: GraphRowLayout[] = [];

  for (const commit of commits) {
    const lanesBefore = active.filter((x) => x !== null).length;
    const incoming = active.flatMap((h, i) => (h === commit.hash ? [i] : []));
    let lane = incoming[0] ?? firstFree(active);
    if (incoming.length === 0) active[lane] = commit.hash;

    // carriles que convergían en este commit se liberan (excepto el propio) y su tramo anterior se curva hacia el nodo
    const prev = rows[rows.length - 1];
    for (const i of incoming) {
      if (i === lane) continue;
      active[i] = null;
      if (prev) prev.edges = prev.edges.map((e) => (e.to === i && e.from === i ? { from: i, to: lane, kind: 'fork' as const } : e));
    }

    const edges: GraphEdge[] = [];
    // carriles pasantes
    active.forEach((h, i) => {
      if (h !== null && i !== lane) edges.push({ from: i, to: i, kind: 'straight' });
    });

    const [first, ...others] = commit.parents;
    if (first === undefined) {
      active[lane] = null;
    } else {
      // varios carriles pueden esperar al mismo padre: al llegar a él, el de índice menor gana y el resto converge
      active[lane] = first;
      edges.push({ from: lane, to: lane, kind: 'straight' });
      for (const p of others) {
        let target = active.indexOf(p);
        if (target < 0) {
          target = firstFree(active);
          active[target] = p;
        }
        edges.push({ from: lane, to: target, kind: 'merge' });
      }
    }

    trimTail(active);
    lane = lane < 0 ? 0 : lane;
    rows.push({
      hash: commit.hash,
      lane,
      color: lane % PALETTE_SIZE,
      lanesBefore,
      incoming,
      edges: dedupe(edges),
      width: Math.max(lane + 1, ...edges.map((e) => Math.max(e.from, e.to) + 1)),
    });
  }
  return rows;
}

function firstFree(active: (string | null)[]): number {
  const i = active.indexOf(null);
  return i >= 0 ? i : active.length;
}

function trimTail(active: (string | null)[]): void {
  while (active.length && active[active.length - 1] === null) active.pop();
}

function dedupe(edges: GraphEdge[]): GraphEdge[] {
  const seen = new Set<string>();
  return edges.filter((e) => {
    const k = `${e.from}-${e.to}-${e.kind}`;
    if (seen.has(k)) return false;
    seen.add(k);
    return true;
  });
}
