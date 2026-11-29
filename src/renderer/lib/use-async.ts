import { useCallback, useEffect, useRef, useState } from 'react';

/** Hook mínimo para queries: datos, carga, error y recarga. */
export function useAsync<T>(fn: () => Promise<T>, deps: unknown[]) {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<Error | null>(null);
  const [loading, setLoading] = useState(true);
  const seq = useRef(0);
  const run = useCallback(() => {
    const id = ++seq.current;
    setLoading(true);
    fn().then(
      (d) => {
        if (id === seq.current) {
          setData(d);
          setError(null);
          setLoading(false);
        }
      },
      (e: Error) => {
        if (id === seq.current) {
          setError(e);
          setLoading(false);
        }
      },
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);
  useEffect(run, [run]);
  return { data, error, loading, reload: run, setData };
}
