export function androidVersionCode(version: string): number {
  const parts = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(alpha|beta|rc)\.([1-9]\d*))?$/.exec(version);
  if (!parts) throw new Error(`Unsupported Android release version: ${version}`);
  const [, major, minor, patch, stage, serial] = parts;
  const base = ((Number(major) * 100 + Number(minor)) * 100 + Number(patch)) * 1000;
  const offset = stage === 'alpha' ? 0 : stage === 'beta' ? 300 : 600;
  const limit = stage === 'rc' ? 399 : 299;
  const code = base + (stage ? offset + Number(serial) : 1000);
  if (Number(minor) > 99 || Number(patch) > 99 || (stage && Number(serial) > limit) || code > 2_100_000_000) {
    throw new Error(`Android versionCode fields out of range: ${version}`);
  }
  return code;
}

if (import.meta.main) {
  const { version } = await Bun.file('src-tauri/tauri.conf.json').json();
  const config = await Bun.file('src-tauri/tauri.android.conf.json').json();
  const expected = androidVersionCode(version);
  if (config.bundle.android.versionCode !== expected) {
    throw new Error(`Set bundle.android.versionCode to ${expected} for ${version}`);
  }
  console.log(expected);
}
