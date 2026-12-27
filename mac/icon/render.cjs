// Renders the drawings to the files the build uses: node mac/icon/render.cjs   (needs Playwright)
// Only for changing the icon. The results are in the repository, so building the app does not need this.
const { chromium } = require("playwright");
const fs = require("fs");
const path = require("path");

(async () => {
  const { icon, background } = await import(path.join(__dirname, "draw.mjs"));
  const browser = await chromium.launch();
  async function save(svg, width, height, scale, file) {
    const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: scale });
    await page.setContent(`<body style="margin:0"><style>svg{display:block;width:${width}px;height:${height}px}</style>${svg}`);
    await page.screenshot({ path: path.join(__dirname, file), omitBackground: true });
    await page.close();
  }
  fs.mkdirSync(path.join(__dirname, "samo.iconset"), { recursive: true });
  for (const size of [16, 32, 128, 256, 512]) {
    for (const scale of [1, 2]) {
      await save(icon({ small: size <= 32 }), size, size, scale, `samo.iconset/icon_${size}x${size}${scale > 1 ? "@2x" : ""}.png`);
    }
  }
  for (const scale of [1, 2]) await save(background(), 640, 400, scale, `dmg${scale > 1 ? "@2x" : ""}.png`);
  await browser.close();
})();
