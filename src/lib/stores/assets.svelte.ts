import { ipc, type AssetInfo } from '../ipc';

class AssetsStore {
  list = $state.raw<AssetInfo[]>([]);
  version = $state(0);
  #byPath = new Map<string, AssetInfo>();
  #epoch = 0;

  has(path: string): boolean {
    void this.version;
    return this.#byPath.has(path);
  }

  get(path: string): AssetInfo | undefined {
    void this.version;
    return this.#byPath.get(path);
  }

  async load(): Promise<void> {
    const epoch = this.#epoch;
    try {
      const list = await ipc.assetsList();
      if (epoch === this.#epoch) this.replace(list);
    } catch (e) {
      console.warn('[kalem] assets_list', e);
    }
  }

  replace(list: AssetInfo[]): void {
    const sorted = [...list].sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0));
    this.#byPath = new Map(sorted.map((a) => [a.path, a]));
    this.list = sorted;
    this.version++;
  }

  upsert(asset: AssetInfo): void {
    const same = this.#byPath.get(asset.path);
    if (same && same.bytes === asset.bytes && same.width === asset.width && same.height === asset.height) return;
    this.replace([...this.list.filter((a) => a.path !== asset.path), asset]);
  }

  reset(): void {
    this.#epoch++;
    this.#byPath = new Map();
    this.list = [];
    this.version++;
  }
}

export const assets = new AssetsStore();
