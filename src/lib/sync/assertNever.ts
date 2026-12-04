export function assertNever(_value: never): never {
  throw new Error('Unhandled Sync reply');
}
