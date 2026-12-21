import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

process.chdir(fileURLToPath(new URL('../..', import.meta.url)));
const desktop = 'app/src-tauri/icons';
const android = 'ports/android/app/src/main';
const res = android + '/res';
const svg = readFileSync('app/design/app-icon.svg', 'utf8');
const mark = svg.replace(/<rect[^>]+\/>/, '');
const tray = mark.replace('0 0 128 128', '16 16 96 96');
const foreground = mark.replace('0 0 128 128', '-6 -6 140 140');
const tmp = mkdtempSync("/tmp/pusya-icons-");
process.on("exit", () => rmSync(tmp, { recursive: true, force: true }));

function render(source, size) {
  writeFileSync(tmp + "/art.svg", source);
  execFileSync("rsvg-convert", ["-w", String(size), "-h", String(size), "-o", tmp + "/out.png", tmp + "/art.svg"], { stdio: "inherit", timeout: 5000 });
  return readFileSync(tmp + "/out.png");
}

const png = (file, source, size) => writeFileSync(file, render(source, size));
function webp(file, source, size) {
  render(source, size);
  execFileSync("magick", [tmp + "/out.png", "-define", "webp:lossless=true", file], { stdio: "inherit", timeout: 5000 });
}

png('app/design/app-icon.png', svg, 1024);
for (const size of [32, 64, 128]) png(`${desktop}/${size}x${size}.png`, svg, size);
for (const size of [30, 44, 71, 89, 107, 142, 150, 284, 310]) {
  png(`${desktop}/Square${size}x${size}Logo.png`, svg, size);
}
png(desktop + '/128x128@2x.png', svg, 256);
png(desktop + '/StoreLogo.png', svg, 50);
png(desktop + '/icon.png', svg, 512);
png(desktop + '/tray-on.png', tray, 64);
png(desktop + '/tray-off.png', tray.replaceAll('#42D9B5', '#8998AF'), 64);

const images = [16, 24, 32, 48, 64, 256].map(size => render(svg, size));
const header = Buffer.alloc(6 + 16 * images.length);
header.writeUInt16LE(1, 2);
header.writeUInt16LE(images.length, 4);
let offset = header.length;
images.forEach((data, i) => {
  const pos = 6 + 16 * i;
  header[pos] = header[pos + 1] = data.readUInt32BE(16) % 256;
  header.writeUInt16LE(1, pos + 4);
  header.writeUInt16LE(32, pos + 6);
  header.writeUInt32LE(data.length, pos + 8);
  header.writeUInt32LE(offset, pos + 12);
  offset += data.length;
});
writeFileSync(desktop + '/icon.ico', Buffer.concat([header, ...images]));

function chunk(id, data) {
  const head = Buffer.alloc(8);
  head.write(id);
  head.writeUInt32BE(data.length + 8, 4);
  return Buffer.concat([head, data]);
}
const sizes = { icp4: 16, icp5: 32, icp6: 64, ic07: 128, ic08: 256, ic09: 512, ic10: 1024 };
writeFileSync(desktop + '/icon.icns', chunk('icns', Buffer.concat(
  Object.entries(sizes).map(([id, size]) => chunk(id, render(svg, size)))
)));

const square = svg.replace(/<rect[^>]+\/>/, '<rect width="128" height="128" fill="#18212D"/>');
const circle = svg.replace(/<rect[^>]+\/>/, '<circle cx="64" cy="64" r="64" fill="#18212D"/>');
png(android + '/ic_launcher-playstore.png', square, 512);
png(res + '/mipmap-xxxhdpi/pusyavpn_launcher.png', svg, 256);
png(res + '/drawable/ic_launcher_background.png', square.replace(/<path[^>]+\/>/g, ''), 432);
png(res + '/drawable/ic_launcher_foreground.png', foreground, 432);
png(res + '/drawable/ic_launcher_monochrome.png', foreground.replaceAll('#42D9B5', '#FFFFFF'), 432);
for (const [density, scale] of Object.entries({mdpi: 1, hdpi: 1.5, xhdpi: 2, xxhdpi: 3, xxxhdpi: 4})) {
  const prefix = res + '/mipmap-' + density + '/ic_launcher';
  webp(prefix + '.webp', svg, 48 * scale);
  webp(prefix + '_round.webp', circle, 48 * scale);
  webp(prefix + '_foreground.webp', foreground, 108 * scale);
}

const [shield, cat] = [...svg.matchAll(/ d="([^"]+)"/g)].map(match => match[1]);
for (const [name, size] of [['ic_logo', 512], ['ic_logo_24', 24]]) {
  writeFileSync(res + '/drawable/' + name + '.xml', `<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="${size}dp" android:height="${size}dp"
    android:viewportWidth="96" android:viewportHeight="96">
    <group android:translateX="-16" android:translateY="-16">
        <path android:pathData="${shield}" android:strokeColor="#42D9B5"
            android:strokeWidth="5.6" android:strokeLineJoin="round" />
        <path android:pathData="${cat}" android:fillColor="#42D9B5" android:fillType="evenOdd" />
    </group>
</vector>
`);
}
writeFileSync(res + '/values/ic_launcher_background.xml',
  '<resources>\n    <color name="ic_launcher_background">#18212D</color>\n</resources>\n');
for (const version of [26, 33]) {
  const dir = res + '/mipmap-anydpi-v' + version;
  mkdirSync(dir, {recursive: true});
  writeFileSync(dir + '/pusyavpn_launcher.xml', `<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
    <background android:drawable="@color/ic_launcher_background" />
    <foreground android:drawable="@mipmap/ic_launcher_foreground" />
${version === 33 ? '    <monochrome android:drawable="@drawable/ic_launcher_monochrome" />\n' : ''}</adaptive-icon>
`);
}
