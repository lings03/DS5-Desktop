import { useCallback, useEffect, useMemo, useReducer } from "react";
import {
  changedKeys,
  initialStaged,
  stagedReducer,
  type StagedAction,
  type StagedAdapter,
  type StagedState,
} from "./staged";

export interface Staged<T> {
  /** What the device holds (null while it is not connected). */
  base: T | null;
  /** What the user is editing; survives a disconnect. */
  draft: T | null;
  /** Keys that differ between the draft and the device. */
  changed: readonly string[];
  dirty: boolean;
  /** The device is there, so the draft can be edited and applied. */
  editable: boolean;
  edit: (draft: T) => void;
  discard: () => void;
}

/** Keeps a draft of `source`, rebasing it whenever the device value changes. */
export function useStaged<T>(source: T | null, adapter: StagedAdapter<T>): Staged<T> {
  const reducer = useMemo(
    () => (state: StagedState<T>, action: StagedAction<T>) => stagedReducer(adapter, state, action),
    [adapter],
  );
  const [state, dispatch] = useReducer(reducer, source, initialStaged<T>);

  useEffect(() => {
    dispatch({ type: "sync", base: source });
  }, [source]);

  const edit = useCallback((draft: T) => dispatch({ type: "edit", draft }), []);
  const discard = useCallback(() => dispatch({ type: "discard" }), []);
  const changed = useMemo(() => changedKeys(adapter, state), [adapter, state]);

  return {
    base: state.base,
    draft: state.draft,
    changed,
    dirty: changed.length > 0,
    editable: state.base !== null,
    edit,
    discard,
  };
}
