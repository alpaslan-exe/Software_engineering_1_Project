/** @author Yaseen (P3)
 * Runs an async loader on mount -> { data, error, loading, reload }. Pass a STABLE loader.
 */
import { useCallback, useEffect, useState } from 'react';

export default function useAsync(loader) {
  const [state, setState] = useState({ data: null, error: null, loading: true });
  const load = useCallback(() => {
    setState((s) => ({ ...s, loading: true, error: null }));
    return loader()
      .then((data) => setState({ data, error: null, loading: false }))
      .catch((error) => setState({ data: null, error, loading: false }));
  }, [loader]);
  useEffect(() => { load(); }, [load]);
  return { ...state, reload: load };
}
