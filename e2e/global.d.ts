export {};

declare global {
  interface Window {
    __TAURI_INTERNALS__: {
      invoke: (cmd: string, args?: object) => Promise<unknown>;
      transformCallback: (cb: (data: unknown) => void, once?: boolean) => number;
    };
  }
}
