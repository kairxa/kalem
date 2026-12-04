import { StateEffect, StateField } from '@codemirror/state';

export const setNoteFocus = StateEffect.define<string | null>();

export const noteFocus = StateField.define<string | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setNoteFocus)) value = e.value;
    return value;
  },
});

export function focusedNote(state: { field: (f: typeof noteFocus, require: false) => string | null | undefined }): string | null {
  return state.field(noteFocus, false) ?? null;
}
