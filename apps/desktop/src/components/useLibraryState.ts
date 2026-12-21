import { useEffect, useState } from "react";
import { backend } from "../api/backend";

/**
 * The libraries are read in the background after the start. `revision` goes up
 * whenever they have changed, so that a search asked too early is asked again;
 * `reading` says that the TronicCAD library is not there yet.
 */
export function useLibraryState(): { revision: number; reading: boolean } {
  const [revision, setRevision] = useState(0);
  const [reading, setReading] = useState(false);
  useEffect(() => {
    let active = true;
    let stop: (() => void) | undefined;
    const changed = () => active && setRevision((count) => count + 1);
    void backend.sources.onChanged(changed).then((unlisten) => {
      if (!active) return unlisten();
      stop = unlisten;
      // The library may have become ready before this was listening.
      changed();
    });
    return () => {
      active = false;
      stop?.();
    };
  }, []);
  useEffect(() => {
    let active = true;
    backend.sources
      .base()
      .then((base) => active && setReading(base.status === "indexing"))
      .catch(() => active && setReading(false));
    return () => {
      active = false;
    };
  }, [revision]);
  return { revision, reading };
}
