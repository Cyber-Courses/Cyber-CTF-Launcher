import { useEffect, useRef, useState } from "react";

/** `value`, changed at most once per `ms`: a value that changes faster (a download's byte count,
 *  many times a second) is shown at a pace the eye can read. The first value shows at once, and
 *  the latest one always shows in the end. */
export function useThrottled<T>(value: T, ms: number): T {
  const [shown, setShown] = useState(value);
  const last = useRef(0);
  useEffect(() => {
    const wait = last.current + ms - Date.now();
    if (wait <= 0) {
      last.current = Date.now();
      setShown(value);
      return;
    }
    const timer = setTimeout(() => {
      last.current = Date.now();
      setShown(value);
    }, wait);
    return () => {
      clearTimeout(timer);
    };
  }, [value, ms]);
  return shown;
}
