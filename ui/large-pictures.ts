// How pdf.js's worker is to draw pictures larger than a web view can hold, put into it when Tine is built (design/24-pdf.md).
//
// pdf.js writes such a picture out in full, 4 bytes a pixel and twice over, and only then makes it smaller. Here it is read as it lies
// in the file (one bit a pixel for most scans) and made smaller row by row, one large picture at a time. What would need more than
// `AT_ONCE` even so is not drawn, and the page is told of every picture that it lacks (`missing_`, viewer.ts).

const WITHIN = String.raw`
const TINE_AT_ONCE = 512 * 1024 * 1024;
const TINE_PIXELS = 2 ** 20;
let tineTurn = Promise.resolve();
function tineInTurn(does) {
  const mine = tineTurn.then(does);
  tineTurn = mine.catch(() => {});
  return mine;
}
function tineTakes(img) {
  const { width, height, numComps, bpc, image, smask, mask } = img;
  const own = image instanceof JpegStream ? 2 * numComps * width * height : Math.ceil(width * numComps * bpc / 8) * height;
  const alpha = smask || (mask instanceof PDFImage ? mask : null);
  return own + (alpha ? tineTakes(alpha) + 2 * alpha.width * alpha.height : 0);
}
function tineSize(width, height) {
  const power = ImageResizer.getReducePower(width, height);
  return [Math.max(1, width >> power), Math.max(1, height >> power)];
}
function tineBounds(from, to) {
  return Uint32Array.from({ length: to + 1 }, (_, i) => Math.floor(i * from / to));
}
function tineBitmap(rgba, width, height, interpolate) {
  const canvas = new OffscreenCanvas(width, height);
  canvas.getContext("2d").putImageData(new ImageData(rgba, width, height), 0, 0);
  return { data: null, width, height, bitmap: canvas.transferToImageBitmap(), interpolate };
}
// How much of each pixel is ones, of 255; "rows": so many are there.
function tineOnes(bits, srcWidth, srcHeight, width, height) {
  const rowBytes = srcWidth + 7 >> 3;
  const [xs, ys] = [tineBounds(srcWidth, width), tineBounds(srcHeight, height)];
  const ones = new Uint8Array(width * height);
  const sums = new Uint32Array(width);
  let row = 0;
  for (; row < height && ys[row + 1] * rowBytes <= bits.length; row++) {
    sums.fill(0);
    for (let y = ys[row]; y < ys[row + 1]; y++) {
      const at = y * rowBytes;
      for (let x = 0, k = 0; x < width; x++) {
        let sum = 0;
        for (const end = xs[x + 1]; k < end; k++) sum += bits[at + (k >> 3)] >> 7 - (k & 7) & 1;
        sums[x] += sum;
      }
    }
    for (let x = 0; x < width; x++) ones[row * width + x] = 255 * sums[x] / ((ys[row + 1] - ys[row]) * (xs[x + 1] - xs[x])) + 0.5;
  }
  return { ones, rows: row };
}
function tineSmallerMask(bits, srcWidth, srcHeight, interpolate, inverseDecode) {
  const [width, height] = tineSize(srcWidth, srcHeight);
  const { ones, rows } = tineOnes(bits, srcWidth, srcHeight, width, height);
  const rgba = new Uint8ClampedArray(width * height * 4);
  for (let i = 0, end = rows * width; i < end; i++) rgba[4 * i + 3] = inverseDecode ? ones[i] : 255 - ones[i];
  return tineBitmap(rgba, width, height, interpolate);
}
async function tineSmaller(img, fullWidth, fullHeight) {
  if (tineTakes(img) > TINE_AT_ONCE) throw new Error("It would need too much memory at once.");
  const [width, height] = tineSize(fullWidth, fullHeight);
  const { width: srcWidth, height: srcHeight, numComps, bpc, colorSpace, image, smask, mask, needsDecode } = img;
  const rgba = new Uint8ClampedArray(width * height * 4);
  const done = () => tineBitmap(rgba, width, height, img.interpolate);
  const rowBytes = srcWidth * numComps * bpc + 7 >> 3;

  // A JPEG gives its colours row by row; all others are there in full, packed as in the file.
  let jpeg = null, raw = null;
  if (image instanceof JpegStream) {
    jpeg = await image.tineParsed();
    if (jpeg.numComponents !== numComps) jpeg = null;
    else jpeg.tineOf = srcHeight;
  }
  if (!jpeg) raw = await img.getImageBytes(srcHeight * rowBytes, { internal: true });
  const there = jpeg ? srcHeight : Math.min(srcHeight, Math.floor(raw.length / rowBytes));
  const comps = (from, n) => {
    if (jpeg) {
      jpeg.tineTop = from;
      return jpeg.getData({ width: srcWidth, height: n });
    }
    return Object.create(img, { height: { value: n } }).getComponents(raw.subarray(from * rowBytes, (from + n) * rowBytes));
  };
  const decoded = (some, n) => {
    if (needsDecode) Object.create(img, { height: { value: n } }).decodeBuffer(some);
    return some;
  };

  if (!jpeg && bpc === 1 && numComps === 1 && !smask && !mask) {
    const two = new Uint8ClampedArray(6);
    colorSpace.fillRgb(two, 2, 1, 2, 1, 1, 1, decoded(Uint8Array.of(0, 1), 1), 0);
    const { ones, rows } = tineOnes(raw, srcWidth, srcHeight, width, height);
    for (let i = 0, end = rows * width; i < end; i++) {
      for (let c = 0; c < 3; c++) rgba[4 * i + c] = two[c] + (two[c + 3] - two[c]) * ones[i] / 255;
      rgba[4 * i + 3] = 255;
    }
    return done();
  }

  const other = smask || (mask instanceof PDFImage ? mask : null);
  const isKey = Array.isArray(mask) && !smask;
  let alpha = null, alphaWidth = srcWidth, alphaHeight = srcHeight;
  if (other) {
    ({ width: alphaWidth, height: alphaHeight } = other);
    alpha = new Uint8ClampedArray(alphaWidth * alphaHeight);
    await other.fillGrayBuffer(alpha, { invertOutput: !smask });
  }
  const matte = smask?.matte ? colorSpace.getRgb(smask.matte, 0) : null;
  const rgbX = Uint32Array.from({ length: fullWidth }, (_, x) => 3 * Math.floor(x * srcWidth / fullWidth));
  const alphaX = Uint32Array.from({ length: fullWidth }, (_, x) => Math.floor(x * alphaWidth / fullWidth));
  const [xs, ys] = [tineBounds(fullWidth, width), tineBounds(fullHeight, height)];
  const rowsAtOnce = Math.min(srcHeight, Math.ceil(TINE_PIXELS / srcWidth));
  const rgb = new Uint8ClampedArray(rowsAtOnce * srcWidth * 3);
  if (isKey) alpha = new Uint8ClampedArray(rowsAtOnce * srcWidth);
  const sums = new Float64Array(fullWidth * 4);
  let start = 0, end = 0;
  for (let row = 0; row < height; row++) {
    sums.fill(0);
    for (let y = ys[row]; y < ys[row + 1]; y++) {
      const srcY = Math.floor(y * srcHeight / fullHeight);
      if (srcY >= there) return done();
      if (srcY >= end) {
        start = srcY;
        end = Math.min(start + rowsAtOnce, there);
        const n = end - start;
        const some = comps(start, n);
        if (isKey) {
          for (let i = 0, k = 0, all = n * srcWidth; i < all; i++, k += numComps) {
            let isSeen = false;
            for (let c = 0; c < numComps; c++) isSeen ||= some[k + c] < mask[2 * c] || some[k + c] > mask[2 * c + 1];
            alpha[i] = isSeen ? 255 : 0;
          }
        }
        colorSpace.fillRgb(rgb, srcWidth, n, srcWidth, n, n, bpc, decoded(some, n), 0);
      }
      const rgbRow = rgb.subarray((srcY - start) * srcWidth * 3);
      const alphaAt = (isKey ? srcY - start : Math.floor(y * alphaHeight / fullHeight)) * alphaWidth;
      if (!alpha) sumOpaqueRow(sums, rgbRow, rgbX);
      else if (matte) sumPreblendedRow(sums, rgbRow, rgbX, alpha, alphaAt, alphaX, matte);
      else sumTransparentRow(sums, rgbRow, rgbX, alpha, alphaAt, alphaX);
    }
    for (let x = 0, at = row * width * 4; x < width; x++, at += 4) {
      let r = 0, g = 0, b = 0, a = 0;
      for (let k = 4 * xs[x], to = 4 * xs[x + 1]; k < to; k += 4) {
        r += sums[k];
        g += sums[k + 1];
        b += sums[k + 2];
        a += sums[k + 3];
      }
      const area = (ys[row + 1] - ys[row]) * (xs[x + 1] - xs[x]);
      const of = alpha ? a : area;
      if (!of) continue;
      rgba[at] = r / of;
      rgba[at + 1] = g / of;
      rgba[at + 2] = b / of;
      rgba[at + 3] = alpha ? a / area : 255;
    }
  }
  return done();
}
class PDFImage {
`;

/** `put` replaces a text that stands there once, and else fails the build. */
export function drawLargePictures(put: (old: string, next: string) => void): void {
  put("class PDFImage {\n", WITHIN);
  put(
    "    const mustBeResized = isOffscreenCanvasSupported && ImageResizer.needsToBeResized(drawWidth, drawHeight);\n",
    `    const mustBeResized = isOffscreenCanvasSupported && ImageResizer.needsToBeResized(drawWidth, drawHeight);
    if (mustBeResized && this.colorSpace.name !== "DeviceRGBA") return tineInTurn(() => tineSmaller(this, drawWidth, drawHeight));
`,
  );
  put(
    "    const computedLength = (width + 7 >> 3) * height;\n    const imgArray = await",
    `    const computedLength = (width + 7 >> 3) * height;
    if (computedLength > TINE_AT_ONCE) throw new Error("It would need too much memory at once.");
    const imgArray = await`,
  );
  put(
    "      if (ImageResizer.needsToBeResized(width, height)) {\n        const data = new Uint8ClampedArray(width * height * 4);\n        convertBlackAndWhiteToRGBA({",
    `      if (ImageResizer.needsToBeResized(width, height)) {
        return tineSmallerMask(imgArray, width, height, interpolate, inverseDecode);
        const data = new Uint8ClampedArray(width * height * 4);
        convertBlackAndWhiteToRGBA({`,
  );
  // rows of a JPEG from "tineTop" on, as in a picture of "tineOf" rows
  put("      scaleY = this.height / height;\n", "      scaleY = this.height / (this.tineOf ?? height), top = this.tineTop ?? 0;\n");
  put("        j = 0 | y * componentScaleY;\n", "        j = 0 | (y + top) * componentScaleY;\n");
  put(
    "  #skipUselessBytes(data) {\n",
    `  async tineParsed() {
    const bytes = this.canAsyncDecodeImageFromBuffer && (await this.stream.asyncGetBytes()) || this.bytes;
    const jpeg = new JpegImage(this.jpegOptions);
    jpeg.parse(this.#skipUselessBytes(bytes));
    return jpeg;
  }
  #skipUselessBytes(data) {
`,
  );
  // a picture that is left out: the page is told
  put(
    "  async buildPaintImageXObject({\n",
    `  _tineMissing() {
    if (this.pageProxyId !== null) this.handler.send("obj", [\`missing_\${this.idFactory.createObjId()}\`, this.pageProxyId, "Image", null]);
  }
  async buildPaintImageXObject({
`,
  );
  put('      const msg = "Image exceeded maximum allowed size and was removed.";\n', '      const msg = "Image exceeded maximum allowed size and was removed.";\n      this._tineMissing();\n');
  put(
    "        isOffscreenCanvasSupported: isOffscreenCanvasSupported && !this.parsingType3Font\n      });\n",
    `        isOffscreenCanvasSupported: isOffscreenCanvasSupported && !this.parsingType3Font
      }).catch(reason => {
        this._tineMissing();
        throw reason;
      });
`,
  );
  put("        this._sendImgData(objId, null, cacheGlobally);\n        return;\n", "        this._tineMissing();\n        this._sendImgData(objId, null, cacheGlobally);\n        return;\n");
  put("      return this._sendImgData(objId, null, cacheGlobally);\n    });\n", "      this._tineMissing();\n      return this._sendImgData(objId, null, cacheGlobally);\n    });\n");
}
