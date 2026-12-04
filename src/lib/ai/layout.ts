const SPINE = 60;
const SHEET = 300;
const PANEL = 360;
const WRITE = 680 + 48 + 236 + 48;

export function shouldFold(windowWidth: number): boolean {
  return windowWidth - SPINE - SHEET - PANEL < WRITE;
}
