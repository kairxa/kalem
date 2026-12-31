import { ipc, type SeriesBookSummary, type SeriesSummary } from '../ipc';
import { deskDock } from './deskDock.svelte';
import { project } from './project.svelte';
import { ui } from './ui.svelte';

class SeriesStore {
  list = $state.raw<SeriesSummary[]>([]);
  loading = $state(false);
  loadError = $state<string | null>(null);
  modalOpen = $state(false);
  modalSeriesId = $state<string | null>(null);
  codexSubView = $state<'codex' | 'timeline'>('codex');
  #seq = 0;

  constructor() {
    deskDock.registerDeskModal(
      'series',
      () => this.modalOpen,
      () => {
        if (!this.modalOpen) return false;
        this.closeModal();
        return true;
      },
    );
    project.onSession(() => {
      this.codexSubView = 'codex';
      if (ui.codexTab === 'series') {
        ui.codexTab = 'cast';
        ui.codexSub = 'cast';
      }
      void this.refreshList();
    });
  }

  get currentSeries(): SeriesSummary | null {
    const openId = project.info?.id;
    if (!openId) return null;
    return this.list.find((s) => s.books.some((b) => b.project_id === openId)) ?? null;
  }

  get needsDeviceSetup(): boolean {
    const sid = project.info?.series_id;
    return Boolean(sid && !this.list.some((s) => s.id === sid));
  }

  get siblingBooks(): SeriesBookSummary[] {
    const openId = project.info?.id;
    const cur = this.currentSeries;
    if (!cur || !openId) return [];
    return cur.books.filter((b) => b.project_id !== openId);
  }

  async refreshList(): Promise<SeriesSummary[]> {
    const seq = ++this.#seq;
    this.loading = true;
    try {
      const next = (await ipc.seriesList()) ?? [];
      if (seq !== this.#seq) return this.list;
      this.list = next;
      this.loadError = null;
      if (ui.codexTab === 'series' && !this.currentSeries && !this.needsDeviceSetup) {
        ui.codexTab = 'cast';
        ui.codexSub = 'cast';
      }
      return next;
    } catch (e) {
      if (seq === this.#seq) {
        this.loadError = e instanceof Error ? e.message : String(e);
      }
      return this.list;
    } finally {
      if (seq === this.#seq) this.loading = false;
    }
  }

  openModal(seriesId?: string | null): void {
    this.modalSeriesId = seriesId ?? this.currentSeries?.id ?? this.list[0]?.id ?? null;
    this.modalOpen = true;
    void this.refreshList();
  }

  closeModal(): void {
    this.modalOpen = false;
  }
}

export const series = new SeriesStore();
