// One wiki page in its own tab: pixel art drawn with half blocks, then the story.
// `node wiki.ts <key> [rare]`, or HME_WIKI=<key> and HME_RARE=1.
import { page } from "./wikipage.ts";
import { t, language } from "./i18n.ts";

const key = process.argv[2] ?? process.env.HME_WIKI ?? "";
const rare = process.argv[3] === "rare" || process.env.HME_RARE === "1";

const ESC = "\x1b[";
const paint = (code: string, text: string) => `${ESC}${code}m${text}${ESC}0m`;
const DIM = "38;2;160;142;118";

let scroll = 0;
function draw() {
  const width = process.stdout.columns || 80;
  const height = process.stdout.rows || 24;
  const lines = page(key, rare, width);
  scroll = Math.max(0, Math.min(scroll, lines.length - (height - 1)));
  const visible = lines.slice(scroll, scroll + height - 1);
  while (visible.length < height - 1) visible.push("");
  visible.push(paint(DIM, t("wiki.footer").slice(0, width - 1)));
  process.stdout.write(`${ESC}H${visible.map((l) => `${l}${ESC}K`).join("\r\n")}`);
}

function quit() {
  process.stdout.write(`${ESC}?1006l${ESC}?1000l${ESC}?25h${ESC}?1049l`);
  process.exit(0);
}

const move = (step: number) => { scroll += step; draw(); };

process.stdout.write(`${ESC}?1049h${ESC}?25l${ESC}?1000h${ESC}?1006h`);
process.stdin.setRawMode(true);
process.stdin.setEncoding("utf8");
process.stdin.on("data", (data: string) => {
  const mouse = [...data.matchAll(/\x1b\[<(\d+);(\d+);(\d+)([Mm])/g)];
  if (mouse.length) {
    for (const [, code, x, y, kind] of mouse) {
      if (code === "64") move(-3);
      else if (code === "65") move(3);
      else if (code === "0" && kind === "M" && Number(y) === process.stdout.rows && Number(x) <= 12) quit();
    }
  } else if (data === "q" || data === "\x1b" || data === "\x03") quit();
  else if (data === "\x1b[A" || data === "k") move(-1);
  else if (data === "\x1b[B" || data === "j") move(1);
  else if (data === "\x1b[5~") move(-10);
  else if (data === "\x1b[6~" || data === " ") move(10);
});
process.stdout.on("resize", draw);
draw();
// The menu may change the language while the page is open.
let spoken = language();
setInterval(() => {
  if (spoken !== language()) {
    spoken = language();
    draw();
  }
}, 1000);
