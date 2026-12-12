"use client";

import { useCallback, useEffect, useRef } from "react";

/** Whether the component is still mounted, for an answer that comes after it may have gone: true
 *  from every mount (React's dev StrictMode unmounts and remounts once, and a cleanup alone left it
 *  false for good) until it unmounts. The same function on every render. */
export function useMounted(): () => boolean {
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  return useCallback(() => mounted.current, []);
}
