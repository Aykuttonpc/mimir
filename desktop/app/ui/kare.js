'use strict';

/*
 * Görüntü kutusu. Kareyi Rust'tan kendisi ister ve bir istek bitmeden yenisini göndermez;
 * bilgisayar yetişemezse kareler birikmez, ara kareler atlanır.
 */
class Picture {
  constructor(session, kind, invoke) {
    Object.assign(this, { session, kind, invoke, after: 0, live: true });
    this.canvas = el('canvas', { className: 'blank' });
    this.canvas.addEventListener('webglcontextlost', (e) => { e.preventDefault(); this.draw = null; });
    this.canvas.addEventListener('webglcontextrestored', () => { this.draw = null; });
    this.#run();
  }

  stop() {
    this.live = false;
    this.canvas.remove();
  }

  async #run() {
    const rest = (ms) => new Promise((done) => setTimeout(done, ms));
    while (this.live) {
      const { clientWidth, clientHeight } = this.canvas;
      if (document.hidden || !clientWidth) { await rest(200); continue; }
      const scale = window.devicePixelRatio || 1;
      try {
        const data = await this.invoke('frame', {
          session: this.session, kind: this.kind, after: this.after,
          width: Math.round(clientWidth * scale), height: Math.round(clientHeight * scale),
        });
        if (this.live && data.byteLength) this.#show(data);
      } catch { await rest(500); }
      await new Promise((done) => requestAnimationFrame(done));
    }
  }

  /** Paket: sıra no, en, boy (u32 LE), ardından boşluksuz Y, U, V. */
  #show(data) {
    const [seq, width, height] = new Uint32Array(data, 0, 3);
    const luma = width * height, w = (width + 1) >> 1, h = (height + 1) >> 1;
    const { canvas } = this;
    if (canvas.width !== width || canvas.height !== height) { canvas.width = width; canvas.height = height; }
    this.draw ??= shader(canvas) ?? plain(canvas);
    this.draw(width, height,
      new Uint8Array(data, 12, luma), new Uint8Array(data, 12 + luma, w * h), new Uint8Array(data, 12 + luma + w * h, w * h));
    this.after = seq;
    canvas.classList.remove('blank');
    this.count = (this.count ?? 0) + 1;
  }
}

/** Renk çevrimini ekran kartı yapar. */
function shader(canvas) {
  const gl = canvas.getContext('webgl', { alpha: false, antialias: false, depth: false, desynchronized: true });
  if (!gl) return null;
  const program = gl.createProgram();
  const add = (type, source) => {
    const part = gl.createShader(type);
    gl.shaderSource(part, source);
    gl.compileShader(part);
    gl.attachShader(program, part);
  };
  add(gl.VERTEX_SHADER, 'attribute vec2 p; varying vec2 at; void main() { at = vec2(p.x + 1., 1. - p.y) / 2.; gl_Position = vec4(p, 0, 1); }');
  add(gl.FRAGMENT_SHADER, `precision mediump float; varying vec2 at; uniform sampler2D y, u, v;
    void main() {
      float l = 1.164 * (texture2D(y, at).r - .0627), b = texture2D(u, at).r - .502, r = texture2D(v, at).r - .502;
      gl_FragColor = vec4(l + 1.596 * r, l - .392 * b - .813 * r, l + 2.017 * b, 1);
    }`);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null;
  gl.useProgram(program);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  const place = gl.getAttribLocation(program, 'p');
  gl.enableVertexAttribArray(place);
  gl.vertexAttribPointer(place, 2, gl.FLOAT, false, 0, 0);
  gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
  ['y', 'u', 'v'].forEach((name, i) => {
    gl.activeTexture(gl.TEXTURE0 + i);
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
    for (const [key, value] of [[gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE], [gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR]])
      gl.texParameteri(gl.TEXTURE_2D, key, value);
    gl.uniform1i(gl.getUniformLocation(program, name), i);
  });
  let size = '';
  return (width, height, ...planes) => {
    const fresh = size !== (size = `${width}x${height}`);
    gl.viewport(0, 0, width, height);
    planes.forEach((plane, i) => {
      const w = i ? (width + 1) >> 1 : width, h = i ? (height + 1) >> 1 : height;
      gl.activeTexture(gl.TEXTURE0 + i);
      if (fresh) gl.texImage2D(gl.TEXTURE_2D, 0, gl.LUMINANCE, w, h, 0, gl.LUMINANCE, gl.UNSIGNED_BYTE, plane);
      else gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, w, h, gl.LUMINANCE, gl.UNSIGNED_BYTE, plane);
    });
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };
}

/** Ekran kartı kullanılamıyorsa: daha yavaş ama her yerde çalışır. */
function plain(canvas) {
  const paper = canvas.getContext('2d', { alpha: false, willReadFrequently: true });
  let image = null;
  return (width, height, y, u, v) => {
    if (image?.width !== width || image.height !== height) image = paper.createImageData(width, height);
    const out = image.data, half = (width + 1) >> 1;
    for (let row = 0, at = 0; row < height; row++) {
      for (let col = 0; col < width; col++, at += 4) {
        const c = (row >> 1) * half + (col >> 1);
        const l = 1.164 * (y[row * width + col] - 16), b = u[c] - 128, r = v[c] - 128;
        out[at] = l + 1.596 * r;
        out[at + 1] = l - .392 * b - .813 * r;
        out[at + 2] = l + 2.017 * b;
        out[at + 3] = 255;
      }
    }
    paper.putImageData(image, 0, 0);
  };
}
