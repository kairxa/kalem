import { Facet, type Extension } from '@codemirror/state';
import { EditorView, placeholder } from '@codemirror/view';
import { messages, type Locale } from '../i18n';

export const editorLocale = Facet.define<Locale, Locale>({ combine: (v) => v[0] ?? 'en' });

const cache = new Map<Locale, Extension>();

export function editorStrings(locale: Locale): Extension {
  let ext = cache.get(locale);
  if (!ext) {
    ext = [editorLocale.of(locale), EditorView.contentAttributes.of({ 'aria-label': messages[locale]['editor.label'] }), placeholder(messages[locale]['editor.beginHere'])];
    cache.set(locale, ext);
  }
  return ext;
}
