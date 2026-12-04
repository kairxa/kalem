let wanted = false;

export const kitGateFocus = {
  want(): void {
    wanted = true;
  },
  take(): boolean {
    const asked = wanted;
    wanted = false;
    return asked;
  },
  pending(): boolean {
    return wanted;
  },
  reset(): void {
    wanted = false;
  },
};
