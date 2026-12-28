// What stands in for the browser around a three.js scene (`scene.rs`): a WebGL2 context made of the
// OpenGL calls in `native` (`webgl.rs`), and the scene's life: load, size, frame. Evaluates to a
// function so that `native` stays out of the scene's reach.
(native, C) => {
  const noop = () => {};
  const say = (...what) => native.log(what.map(String).join(' '));
  globalThis.console = { log: say, info: say, debug: say, warn: say, error: say, assert: noop };
  globalThis.performance = { now: () => native.now() };

  // ---- WebGL2 over OpenGL 4.1 core ----
  // WebGL hands out objects where OpenGL has numbers; null is number 0, or the canvas for a framebuffer.
  class WebGLObject {
    constructor(id) {
      this.id = id;
    }
  }
  const id = (object) => (object ? object.id : 0);
  let canvasFramebuffer = 0;
  let drawingToCanvas = true;
  const pixelStore = { flipY: false, premultiply: false };

  // `texStorage*` came with OpenGL 4.2: each level is made empty instead, in a format and type the
  // internal format takes.
  const integerFormat = (internal) =>
    (internal >= C.RGBA32UI && internal <= C.RGB8I) || (internal >= C.R8I && internal <= C.RG32UI);
  const emptyAs = (internal) => {
    switch (internal) {
      case C.DEPTH_COMPONENT16:
      case C.DEPTH_COMPONENT24:
      case C.DEPTH_COMPONENT32F:
        return [C.DEPTH_COMPONENT, C.FLOAT];
      case C.DEPTH24_STENCIL8:
        return [C.DEPTH_STENCIL, C.UNSIGNED_INT_24_8];
      case C.DEPTH32F_STENCIL8:
        return [C.DEPTH_STENCIL, C.FLOAT_32_UNSIGNED_INT_24_8_REV];
    }
    return integerFormat(internal) ? [C.RGBA_INTEGER, C.UNSIGNED_BYTE] : [C.RGBA, C.UNSIGNED_BYTE];
  };
  const half = (size, level) => Math.max(1, size >> level);

  const pixels = (source, offset = 0) => {
    if (source == null) return null;
    if (!ArrayBuffer.isView(source)) throw new Error('pictures, videos and canvases cannot be used as textures here');
    if (pixelStore.premultiply) throw new Error('premultiplyAlpha on a data texture is not supported here');
    return offset ? source.subarray(offset) : source;
  };
  // WebGL's own flag, unknown to OpenGL: the rows are turned over before they go in
  const flipped = (source, height, depth = 1) => {
    if (!source || !pixelStore.flipY || height < 2) return source;
    const rows = height * depth;
    const row = source.length / rows;
    if (!Number.isInteger(row)) return source;
    const turned = source.slice();
    for (let y = 0; y < rows; y++) {
      const slice = Math.floor(y / height) * height;
      turned.set(source.subarray(y * row, (y + 1) * row), (2 * slice + height - 1 - y) * row);
    }
    return turned;
  };

  // GLSL ES 3.00 is close enough to desktop GLSL 4.10 that only the version line changes; GLSL ES
  // 1.00 (no version line) gets the names it uses that desktop core dropped.
  const desktop = (source, type) => {
    if (/^\s*#version 300 es/.test(source)) return source.replace(/^\s*#version 300 es[^\n]*/, '#version 410 core');
    const names = '#define texture2D texture\n#define textureCube texture\n';
    const own =
      type === C.VERTEX_SHADER
        ? '#define attribute in\n#define varying out\n'
        : '#define varying in\nlayout(location = 0) out vec4 fraktvlizerColour;\n#define gl_FragColor fraktvlizerColour\n';
    return '#version 410 core\n' + names + own + source.replace(/^\s*#(version|extension).*$/gm, '');
  };

  const extensions = {
    EXT_color_buffer_float: {},
    EXT_color_buffer_half_float: {},
    OES_texture_float_linear: {},
    EXT_texture_filter_anisotropic: { TEXTURE_MAX_ANISOTROPY_EXT: 0x84fe, MAX_TEXTURE_MAX_ANISOTROPY_EXT: 0x84ff },
  };

  const gl = { ...C };
  // the calls that mean the same in both, taking only numbers
  for (const name of native.plain) gl[name] = native[name];

  for (const kind of ['Buffer', 'Texture', 'Framebuffer', 'Renderbuffer', 'VertexArray']) {
    gl['create' + kind] = () => new WebGLObject(native.make(kind));
    gl['delete' + kind] = (object) => {
      if (object && object.id) native.remove(kind, object.id);
      if (object) object.id = 0;
    };
    gl['is' + kind] = (object) => object instanceof WebGLObject && object.id !== 0;
  }
  const uniform = (name) => {
    const send = native[name];
    return name.startsWith('uniformMatrix')
      ? (at, transpose, value) => at && send(at.id, transpose, value)
      : (at, ...values) => at && send(at.id, ...values);
  };
  for (const name of native.uniforms) gl[name] = uniform(name);

  Object.assign(gl, {
    getContextAttributes: () => ({ alpha: true, depth: true, stencil: true, antialias: true, premultipliedAlpha: true }),
    isContextLost: () => false,
    getSupportedExtensions: () => Object.keys(extensions),
    getExtension: (name) => extensions[name] ?? null,
    getShaderPrecisionFormat: () => ({ rangeMin: 127, rangeMax: 127, precision: 23 }),
    getError: () => native.getError(),
    getParameter(name) {
      switch (name) {
        case C.VERSION:
          return 'WebGL 2.0 (Fraktvlizer)';
        case C.SHADING_LANGUAGE_VERSION:
          return 'WebGL GLSL ES 3.00 (Fraktvlizer)';
        case C.VENDOR:
        case C.RENDERER:
          return 'Fraktvlizer';
        case C.VIEWPORT:
        case C.SCISSOR_BOX:
          return new Int32Array(native.getIntegers(name));
        case C.IMPLEMENTATION_COLOR_READ_FORMAT:
          return C.RGBA;
        case C.IMPLEMENTATION_COLOR_READ_TYPE:
          return C.UNSIGNED_BYTE;
      }
      return native.getIntegers(name)[0];
    },

    bindBuffer: (target, buffer) => native.bindBuffer(target, id(buffer)),
    bindBufferBase: (target, index, buffer) => native.bindBufferBase(target, index, id(buffer)),
    bindTexture: (target, texture) => native.bindTexture(target, id(texture)),
    bindRenderbuffer: (target, buffer) => native.bindRenderbuffer(target, id(buffer)),
    bindVertexArray: (array) => native.bindVertexArray(id(array)),
    bindFramebuffer(target, framebuffer) {
      if (target !== C.READ_FRAMEBUFFER) drawingToCanvas = !framebuffer;
      native.bindFramebuffer(target, framebuffer ? framebuffer.id : canvasFramebuffer);
    },
    framebufferTexture2D: (target, at, face, texture, level) => native.framebufferTexture2D(target, at, face, id(texture), level),
    framebufferTextureLayer: (target, at, texture, level, layer) =>
      native.framebufferTextureLayer(target, at, id(texture), level, layer),
    framebufferRenderbuffer: (target, at, kind, buffer) => native.framebufferRenderbuffer(target, at, kind, id(buffer)),
    // the canvas is a framebuffer of ours, whose picture is its first attachment and not BACK
    drawBuffers: (list) => native.drawBuffers(list.map((to) => (drawingToCanvas && to === C.BACK ? C.COLOR_ATTACHMENT0 : to))),
    readBuffer: (from) => native.readBuffer(from === C.BACK ? C.COLOR_ATTACHMENT0 : from),
    // only hints
    invalidateFramebuffer: noop,
    hint: noop,

    bufferData(target, data, usage, offset = 0, length = 0) {
      if (typeof data === 'number') return native.bufferSize(target, data, usage);
      const view = ArrayBuffer.isView(data) ? data : new Uint8Array(data);
      native.bufferData(target, offset || length ? view.subarray(offset, length ? offset + length : undefined) : view, usage);
    },
    bufferSubData(target, at, data, offset = 0, length = 0) {
      const view = ArrayBuffer.isView(data) ? data : new Uint8Array(data);
      native.bufferSubData(target, at, offset || length ? view.subarray(offset, length ? offset + length : undefined) : view);
    },

    pixelStorei(name, value) {
      if (name === C.UNPACK_FLIP_Y_WEBGL) pixelStore.flipY = !!value;
      else if (name === C.UNPACK_PREMULTIPLY_ALPHA_WEBGL) pixelStore.premultiply = !!value;
      else if (name !== C.UNPACK_COLORSPACE_CONVERSION_WEBGL) native.pixelStorei(name, value);
    },
    texImage2D(target, level, internal, width, height, border, format, type, source, offset) {
      if (type === undefined) throw new Error('pictures, videos and canvases cannot be used as textures here');
      native.texImage2D(target, level, internal, width, height, format, type, flipped(pixels(source, offset), height));
    },
    texImage3D(target, level, internal, width, height, depth, border, format, type, source, offset) {
      native.texImage3D(target, level, internal, width, height, depth, format, type, flipped(pixels(source, offset), height, depth));
    },
    texSubImage2D(target, level, x, y, width, height, format, type, source, offset) {
      if (type === undefined) throw new Error('pictures, videos and canvases cannot be used as textures here');
      native.texSubImage2D(target, level, x, y, width, height, format, type, flipped(pixels(source, offset), height));
    },
    texSubImage3D(target, level, x, y, z, width, height, depth, format, type, source, offset) {
      const data = flipped(pixels(source, offset), height, depth);
      native.texSubImage3D(target, level, x, y, z, width, height, depth, format, type, data);
    },
    texStorage2D(target, levels, internal, width, height) {
      const [format, type] = emptyAs(internal);
      const faces = target === C.TEXTURE_CUBE_MAP ? 6 : 1;
      const first = faces === 6 ? C.TEXTURE_CUBE_MAP_POSITIVE_X : target;
      for (let level = 0; level < levels; level++)
        for (let face = 0; face < faces; face++)
          native.texImage2D(first + face, level, internal, half(width, level), half(height, level), format, type, null);
      native.texParameteri(target, C.TEXTURE_MAX_LEVEL, levels - 1);
    },
    texStorage3D(target, levels, internal, width, height, depth) {
      const [format, type] = emptyAs(internal);
      for (let level = 0; level < levels; level++) {
        const layers = target === C.TEXTURE_3D ? half(depth, level) : depth;
        native.texImage3D(target, level, internal, half(width, level), half(height, level), layers, format, type, null);
      }
      native.texParameteri(target, C.TEXTURE_MAX_LEVEL, levels - 1);
    },

    createShader: (type) => Object.assign(new WebGLObject(native.createShader(type)), { type }),
    shaderSource(shader, source) {
      shader.source = source;
      native.shaderSource(shader.id, desktop(source, shader.type));
    },
    getShaderSource: (shader) => shader.source,
    compileShader: (shader) => native.compileShader(shader.id),
    deleteShader: (shader) => native.deleteShader(id(shader)),
    getShaderInfoLog: (shader) => native.getShaderInfoLog(shader.id),
    getShaderParameter: (shader, name) => (name === C.SHADER_TYPE ? shader.type : !!native.getShaderiv(shader.id, name)),
    createProgram: () => new WebGLObject(native.createProgram()),
    attachShader: (program, shader) => native.attachShader(program.id, shader.id),
    detachShader: (program, shader) => native.detachShader(program.id, shader.id),
    linkProgram: (program) => native.linkProgram(program.id),
    validateProgram: noop,
    useProgram: (program) => native.useProgram(id(program)),
    deleteProgram: (program) => native.deleteProgram(id(program)),
    getProgramInfoLog: (program) => native.getProgramInfoLog(program.id),
    getProgramParameter(program, name) {
      const value = native.getProgramiv(program.id, name);
      return name === C.LINK_STATUS || name === C.VALIDATE_STATUS || name === C.DELETE_STATUS ? !!value : value;
    },
    bindAttribLocation: (program, at, name) => native.bindAttribLocation(program.id, at, name),
    getAttribLocation: (program, name) => native.getAttribLocation(program.id, name),
    getActiveAttrib: (program, at) => native.getActive(false, program.id, at),
    getActiveUniform: (program, at) => native.getActive(true, program.id, at),
    getUniformLocation(program, name) {
      const at = native.getUniformLocation(program.id, name);
      return at < 0 ? null : new WebGLObject(at);
    },
    getUniformBlockIndex: (program, name) => native.getUniformBlockIndex(program.id, name),
    uniformBlockBinding: (program, index, binding) => native.uniformBlockBinding(program.id, index, binding),
  });

  // ---- The scene ----
  const canvas = {
    width: 1,
    height: 1,
    style: {},
    addEventListener: noop,
    removeEventListener: noop,
    setAttribute: noop,
    getContext: (kind) => (kind === 'webgl2' ? gl : null),
  };
  gl.canvas = canvas;
  let THREE, scene, renderer, state, failed;
  let made = false;
  let frame = 0;
  let last = null;
  const inputs = {};
  let declared = [];

  // ISF's input types, as the helper's `ParamKind` reads them
  const kindOf = (input) => {
    switch (String(input.TYPE).toLowerCase()) {
      case 'float':
        return { Number: { min: Number(input.MIN ?? 0), max: Number(input.MAX ?? 1) } };
      case 'bool':
        return 'Toggle';
      case 'event':
        return 'Event';
      case 'long': {
        const values = (input.VALUES ?? []).map(Number);
        return { Choice: { names: values.map((value, at) => String(input.LABELS?.[at] ?? value)), values } };
      }
    }
    // colours and points stay at the scene's default, as a plugin's text values do
    return { Unsupported: 0 };
  };

  return {
    load(three, module) {
      THREE = three;
      scene = module;
      for (const name of ['create', 'update', 'render'])
        if (typeof scene[name] !== 'function') throw new Error(`the file exports no ${name}(), so it is no scene for this app`);
      declared = (scene.inputs ?? []).filter((input) => input && input.NAME);
      for (const input of declared) inputs[input.NAME] = input.DEFAULT;
      return JSON.stringify(
        declared.map((input) => ({
          name: String(input.LABEL ?? input.NAME),
          kind: kindOf(input),
          default: Number.isFinite(Number(input.DEFAULT)) ? Number(input.DEFAULT) : 0,
        })),
      );
    },
    size(framebuffer, width, height) {
      canvasFramebuffer = framebuffer;
      canvas.width = width;
      canvas.height = height;
      if (!renderer) {
        renderer = new THREE.WebGLRenderer({ canvas, context: gl, antialias: true, alpha: true });
        renderer.debug.onShaderError = (_, program, vertex, fragment) => {
          const why = [vertex, fragment].map(gl.getShaderInfoLog).concat(gl.getProgramInfoLog(program)).filter(Boolean).join(' ');
          throw new Error('a shader does not compile: ' + why);
        };
      }
      renderer.resetState();
      renderer.setSize(width, height, false);
      if (made) return void scene.resize?.(state, { width, height });
      const done = (value) => {
        state = value;
        made = true;
        // it may have been resized while it was being made
        if (canvas.width !== width || canvas.height !== height) scene.resize?.(state, { width: canvas.width, height: canvas.height });
      };
      const making = scene.create({ THREE, renderer, canvas, width, height, inputs });
      if (typeof making?.then === 'function') making.then(done, (error) => (failed = error));
      else done(making);
    },
    frame(time, ...values) {
      if (failed) throw failed;
      // the helper's own blits moved OpenGL's state under three.js since the last frame
      renderer.resetState();
      gl.bindFramebuffer(C.FRAMEBUFFER, null);
      gl.clear(C.COLOR_BUFFER_BIT | C.DEPTH_BUFFER_BIT | C.STENCIL_BUFFER_BIT);
      if (!made) return;
      declared.forEach((input, at) => {
        const kind = String(input.TYPE).toLowerCase();
        if (kind === 'float' || kind === 'long') inputs[input.NAME] = values[at];
        else if (kind === 'bool' || kind === 'event') inputs[input.NAME] = values[at] >= 0.5;
      });
      const { width, height } = canvas;
      const delta = last === null ? 0 : Math.max(0, time - last);
      last = time;
      scene.update(state, { time, delta, frame: frame++, width, height, inputs });
      scene.render(state, { time, delta, frame, width, height, inputs });
    },
  };
};
