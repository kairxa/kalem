import type { MockBackend } from './mock-backend';

export type AiMockEmit = (event: string, payload: unknown) => void;

export interface AiMockInstance {
  isCommand(cmd: string): boolean;
  handle(cmd: string, args: Record<string, unknown>): Promise<unknown>;
  controls: Record<string, unknown>;
}

export type AiMockFactory = (backend: MockBackend, emit: AiMockEmit) => AiMockInstance;
