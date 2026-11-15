/**
 * Staged editing: the user edits a draft; the device keeps its values until
 * the draft is applied. Pure functions, so the rules are testable without React.
 *
 * - `base` is what the device holds right now (null while it is gone).
 * - `anchor` is the last base the draft was taken from. It survives a
 *   disconnect, so edits are not lost when the controller drops for a moment.
 * - When a new base arrives the draft is rebased: fields the user changed keep
 *   the user's value, everything else follows the device.
 */

export interface StagedAdapter<T> {
  /** Keys (field names, slot indices) whose values differ between a and b. */
  diff(a: T, b: T): string[];
  /** The draft's changes (relative to `from`) applied onto `onto`. */
  rebase(from: T, onto: T, draft: T): T;
}

export interface StagedState<T> {
  base: T | null;
  anchor: T | null;
  draft: T | null;
}

export type StagedAction<T> =
  | { type: "sync"; base: T | null }
  | { type: "edit"; draft: T }
  | { type: "discard" };

export function initialStaged<T>(base: T | null): StagedState<T> {
  return { base, anchor: base, draft: base };
}

export function stagedReducer<T>(adapter: StagedAdapter<T>, state: StagedState<T>, action: StagedAction<T>): StagedState<T> {
  switch (action.type) {
    case "sync": {
      if (action.base === null) {
        return state.base === null ? state : { ...state, base: null };
      }
      if (state.anchor === null || state.draft === null) {
        return initialStaged(action.base);
      }
      if (state.base === action.base && state.anchor === action.base) {
        return state;
      }
      const draft = adapter.rebase(state.anchor, action.base, state.draft);
      return { base: action.base, anchor: action.base, draft };
    }
    case "edit":
      return state.anchor === null ? state : { ...state, draft: action.draft };
    case "discard":
      return { ...state, draft: state.anchor };
  }
}

export function changedKeys<T>(adapter: StagedAdapter<T>, state: StagedState<T>): string[] {
  return state.anchor !== null && state.draft !== null ? adapter.diff(state.anchor, state.draft) : [];
}

/** Adapter for flat objects, compared field by field. */
export function objectAdapter<T extends object>(
  equals: (key: keyof T, a: T[keyof T], b: T[keyof T]) => boolean = (_key, a, b) => Object.is(a, b),
): StagedAdapter<T> {
  const keysOf = (value: T) => Object.keys(value) as Array<keyof T>;
  return {
    diff: (a, b) => keysOf(a).filter((key) => !equals(key, a[key], b[key])).map(String),
    rebase: (from, onto, draft) => {
      const next = { ...onto };
      for (const key of keysOf(draft)) {
        if (!equals(key, from[key], draft[key])) {
          next[key] = draft[key];
        }
      }
      return next;
    },
  };
}

/** Adapter for fixed-length tables, compared entry by entry. */
export function listAdapter<E>(equals: (a: E, b: E) => boolean = Object.is): StagedAdapter<readonly E[]> {
  return {
    diff: (a, b) => {
      const length = Math.max(a.length, b.length);
      const keys: string[] = [];
      for (let index = 0; index < length; index += 1) {
        const left = a[index];
        const right = b[index];
        if (left === undefined || right === undefined || !equals(left, right)) {
          keys.push(String(index));
        }
      }
      return keys;
    },
    rebase: (from, onto, draft) =>
      onto.map((entry, index) => {
        const original = from[index];
        const edited = draft[index];
        return original !== undefined && edited !== undefined && !equals(original, edited) ? edited : entry;
      }),
  };
}
