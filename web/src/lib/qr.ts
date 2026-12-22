// A QR code of an address another device opens (the local settings' 远程访问, SPEC 7), as the outline of one SVG path
// in module units: no canvas, no markup strings, nothing fetched. The encoding is qrcode-generator's (MIT).

import qrcode from "qrcode-generator";

export interface QrShape {
  // Modules per side, without the quiet zone around them.
  size: number;
  // The dark modules, each run in a row one rectangle.
  path: string;
}

export function qrShape(text: string): QrShape {
  const code = qrcode(0, "M");
  code.addData(text, "Byte");
  code.make();
  const size = code.getModuleCount();
  let path = "";
  for (let row = 0; row < size; row += 1) {
    for (let column = 0; column < size; column += 1) {
      if (!code.isDark(row, column)) continue;
      let end = column;
      while (end + 1 < size && code.isDark(row, end + 1)) end += 1;
      const width = end - column + 1;
      path += `M${column} ${row}h${width}v1h-${width}z`;
      column = end;
    }
  }
  return {size, path};
}
