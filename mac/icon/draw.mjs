// Draws the app icon as SVG. Speech, the bars, turns into text, the cursor.
//   import { icon } from "./draw.mjs"; icon({ small })
// `small` is the drawing for 16 and 32 points: fewer, thicker bars, so that they stay apart.

const color = { top: "#ff8a4f", bottom: "#ee4f22", bars: "#ffffff", cursor: "#2a0f07" };

/** Apple's icon shape: 824 of 1024 wide, with corners that bend gradually. */
function body(x = 100, size = 824) {
  const r = size * 0.225, e = x + size;
  // one corner, from the top edge to the side, as distances from the corner in radii
  const curve = [[1.52866, 0], [1.08849, 0], [0.86841, 0], [0.63149, 0.07491], [0.37282, 0.16906], [0.16906, 0.37282],
    [0.07491, 0.63149], [0, 0.86841], [0, 1.08849], [0, 1.52866]].map(([a, b]) => [a * r, b * r]);
  const corner = (place, back) => {
    const p = (back ? [...curve].reverse() : curve).map(([a, b]) => place(a, b).map((n) => n.toFixed(2)).join(" "));
    return `${p[0]} C${p.slice(1, 4)} C${p.slice(4, 7)} C${p.slice(7)}`;
  };
  return `M${corner((a, b) => [e - a, x + b])} L${corner((a, b) => [e - a, e - b], true)} ` +
    `L${corner((a, b) => [x + a, e - b])} L${corner((a, b) => [x + a, x + b], true)} Z`;
}

export function icon({ small = false } = {}) {
  const c = color, mid = 512;
  const g = small
    ? { w: 76, gap: 62, heights: [150, 380, 230], stem: 66, tall: 500, serif: 220, round: 14 }
    : { w: 48, gap: 40, heights: [84, 216, 372, 248, 132], stem: 40, tall: 460, serif: 148, round: 12 };
  const step = g.w + g.gap, bars = g.heights.length * step;
  const width = bars + g.serif / 2 + g.stem / 2 + (small ? 14 : 30);
  let x = mid - width / 2;
  const line = (x, h, w, fill) => `<rect x="${x}" y="${mid - h / 2}" width="${w}" height="${h}" rx="${w / 2}" fill="${fill}"/>`;
  const drawn = g.heights.map((h, i) => line(x + i * step, h, g.w, c.bars)).join("");
  const cx = x + width - g.serif / 2, t = mid - g.tall / 2, b = mid + g.tall / 2;
  const serif = (y) => `<rect x="${cx - g.serif / 2}" y="${y}" width="${g.serif}" height="${g.stem}" rx="${g.round}" fill="${c.cursor}"/>`;
  const cursor = `<rect x="${cx - g.stem / 2}" y="${t}" width="${g.stem}" height="${g.tall}" rx="${g.round}" fill="${c.cursor}"/>` +
    serif(t) + serif(b - g.stem);
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">
<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop stop-color="${c.top}"/><stop offset="1" stop-color="${c.bottom}"/></linearGradient>
<linearGradient id="e" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#fff" stop-opacity=".4"/><stop offset=".5" stop-color="#fff" stop-opacity="0"/></linearGradient>
<filter id="s" x="-20%" y="-20%" width="140%" height="140%"><feDropShadow dx="0" dy="10" stdDeviation="10" flood-opacity=".3"/></filter>
<clipPath id="c"><path d="${body()}"/></clipPath></defs>
<path d="${body()}" fill="url(#g)" filter="url(#s)"/>
<path d="${body()}" fill="none" stroke="url(#e)" stroke-width="8" clip-path="url(#c)"/>
${drawn}${cursor}</svg>`;
}

/** Behind the two icons in the installer window, 640 by 400. mac/dmg-settings.py has the places of the icons. */
export function background() {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 640 400">
<rect width="640" height="400" fill="#f6f1ec"/>
<text x="320" y="70" text-anchor="middle" font-family="Inter" font-weight="600" font-size="20" fill="#2a0f07">Drag samo into Applications</text>
<path d="M276 200 H358 M340 180 L360 200 L340 220" fill="none" stroke="#ee4f22" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"/>
</svg>`;
}
