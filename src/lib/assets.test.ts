import { describe, expect, it } from 'vitest';

import contract from '../../src-tauri/tests/fixtures/contract/assets.json';
import { REFUSALS, assetFileName, assetSlug, isImagePath, refusalCode, relativeAsset, resolveAsset } from './assets';

describe('asset path rules (contract/assets.json, same cases as Rust core/assets.rs)', () => {
  it.each(contract.resolve.map((c) => [c.doc, c.src, c.want, c.why] as const))('resolve(%j, %j) → %j (%s)', (doc, src, want) => {
    expect(resolveAsset(doc, src)).toBe(want);
  });

  it.each(contract.relative.map((c) => [c.doc, c.asset, c.want] as const))('relative(%j, %j) → %j', (doc, asset, want) => {
    expect(relativeAsset(doc, asset)).toBe(want);
    expect(resolveAsset(doc, want)).toBe(asset);
  });

  it('round-trips every doc × asset', () => {
    for (const doc of contract.round_trip.docs) {
      for (const asset of contract.round_trip.assets) {
        expect(resolveAsset(doc, relativeAsset(doc, asset)), `${doc} → ${asset}`).toBe(asset);
      }
    }
  });

  it.each(contract.names.map((c) => [c.name, c.slug] as const))('slug(%j) → %j', (name, slug) => {
    expect(assetSlug(name)).toBe(slug);
  });

  it('the refusal messages are Rust\'s, code for code (contract refusals.messages); a detail after ": " keeps the code', () => {
    expect(Object.entries(REFUSALS).map(([code, message]) => ({ code, message }))).toEqual(contract.refusals.messages);
    for (const { code, message } of contract.refusals.messages) expect(refusalCode(message)).toBe(code);
    expect(refusalCode("the image can't be converted: Encoding error")).toBe('convert');
    expect(refusalCode('something else')).toBeNull();
    expect(refusalCode('the file is empty, really')).toBeNull();
  });

  it('names files <slug>-<hash12>.<ext>', () => {
    expect(assetFileName('Lantern Festival.PNG', '0f3a9c21b7d4e5f6', 'png')).toBe('lantern-festival-0f3a9c21b7d4.png');
  });

  it('knows the image extensions', () => {
    expect(isImagePath('_assets/a.PNG')).toBe(true);
    expect(isImagePath('x.jpeg')).toBe(true);
    expect(isImagePath('x.svg')).toBe(false);
    expect(isImagePath('kalem.yaml')).toBe(false);
    expect(isImagePath('x.png.md')).toBe(false);
  });
});
