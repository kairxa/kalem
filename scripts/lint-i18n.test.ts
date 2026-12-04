import { describe, expect, it } from 'vitest';

import { lintSvelte } from './lint-i18n';

const kinds = (src: string) => lintSvelte(src).map((f) => `${f.line}:${f.kind}:${f.text}`);

describe('lint-i18n', () => {
  it('passes text that goes through t(), expressions and blocks', () => {
    const src = `<script lang="ts">
  const label = 'Not checked: script';
</script>
<button title={t('x')} aria-label={t('y', { n })} onclick={() => a > b && go('Literal in code')}>
  {t('binder.new')}
</button>
{#if open}{name}{:else}<span>{\`tmpl \${t('a')} {}\`}</span>{/if}
<p>{count} · {total}</p>
<style>.x::after { content: 'Not checked: style'; }</style>
<!-- a comment with words -->`;
    expect(kinds(src)).toEqual([]);
  });

  it('flags hard-coded text nodes with their line', () => {
    expect(kinds('<div>\n  <p>Contents</p>\n</div>')).toEqual(['2:text:Contents']);
    expect(kinds('<p>{n} words</p>')).toEqual(['1:text:words']);
    expect(kinds('<p>Daftar Isi &amp; lainnya</p>')).toEqual(['1:text:Daftar Isi lainnya']);
  });

  it('flags literal user-facing attributes, also around an expression', () => {
    expect(kinds('<button title="Close">x</button>')).toEqual(['1:attr:title="Close"', '1:text:x']);
    expect(kinds('<input placeholder=\'Search\' />')).toEqual(['1:attr:placeholder="Search"']);
    expect(kinds('<img alt="Cover {name}" src="a.png" />')).toEqual(['1:attr:alt="Cover"']);
    expect(kinds('<Icon label=Settings />')).toEqual(['1:attr:label=Settings']);
    expect(kinds('<b aria-label="Tutup"></b>')).toEqual(['1:attr:aria-label="Tutup"']);
    expect(kinds('<div class="spine" data-testid="binder-node" title="·" aria-hidden="true"></div>')).toEqual([]);
  });

  it('allows the reviewed brand mark only', () => {
    expect(kinds('<span class="brand">Kalem</span>')).toEqual([]);
    expect(kinds('<h1>Kal<b>e</b>m</h1>')).toEqual([]);
    expect(kinds('<h1>Kal<b>a</b>m</h1>')).toEqual(['1:text:Kal', '1:text:a', '1:text:m']);
    expect(kinds('<span>Kalem app</span>')).toEqual(['1:text:Kalem app']);
  });

  it('flags emoji anywhere, but not typographic ©', () => {
    expect(kinds('<script>const ok = "✅";</script><p>{t("a")} 🎉</p>')).toEqual(['1:emoji:✅', '1:emoji:🎉']);
    expect(kinds('<p>{t("a")} ©</p>')).toEqual([]);
  });
});
