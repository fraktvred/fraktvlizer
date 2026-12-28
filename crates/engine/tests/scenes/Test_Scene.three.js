// The scene test's own (`tests/scene.rs`): a red square in the top left quarter, blue as bright as
// Blue says, nothing elsewhere; instanced, textured and through a render target, as real scenes are.
import { DataTexture } from 'three';

export const inputs = [
  { NAME: 'blue', LABEL: 'Blue', TYPE: 'float', DEFAULT: 1, MIN: 0, MAX: 2 },
  { NAME: 'shown', TYPE: 'bool', DEFAULT: true },
  { NAME: 'mode', TYPE: 'long', DEFAULT: 3, VALUES: [1, 3], LABELS: ['One', 'Three'] },
  { NAME: 'tint', TYPE: 'color', DEFAULT: [1, 0, 0, 1] },
];

export async function create({ THREE, renderer, inputs }) {
  await null;
  const scene = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-1, 1, 1, -1, -1, 1);
  const texture = new DataTexture(new Uint8Array([255, 255, 255, 255]), 1, 1);
  texture.needsUpdate = true;
  const material = new THREE.ShaderMaterial({
    uniforms: { map: { value: texture }, tint: { value: new THREE.Vector4(...inputs.tint) }, blue: { value: 0 } },
    vertexShader: 'varying vec2 at; void main() { at = uv; gl_Position = projectionMatrix * viewMatrix * instanceMatrix * vec4(position, 1.0); }',
    fragmentShader:
      'uniform sampler2D map; uniform vec4 tint; uniform float blue; varying vec2 at;' +
      'void main() { gl_FragColor = texture2D(map, at) * vec4(tint.rg, blue, 1.0); }',
  });
  const mesh = new THREE.InstancedMesh(new THREE.PlaneGeometry(1, 1), material, 1);
  mesh.setMatrixAt(0, new THREE.Matrix4().makeTranslation(-0.5, 0.5, 0));
  scene.add(mesh);
  const target = new THREE.WebGLRenderTarget(64, 64, { type: THREE.HalfFloatType, magFilter: THREE.NearestFilter });
  const copy = new THREE.Scene();
  copy.add(
    new THREE.Mesh(
      new THREE.PlaneGeometry(2, 2),
      new THREE.ShaderMaterial({
        transparent: true,
        uniforms: { map: { value: target.texture } },
        vertexShader: 'varying vec2 at; void main() { at = uv; gl_Position = vec4(position.xy, 0.0, 1.0); }',
        fragmentShader: 'uniform sampler2D map; varying vec2 at; void main() { gl_FragColor = texture2D(map, at); }',
      }),
    ),
  );
  return { renderer, scene, camera, mesh, material, target, copy };
}

export function update(state, { inputs }) {
  state.material.uniforms.blue.value = inputs.mode === 3 ? inputs.blue / 2 : 0;
  state.mesh.visible = inputs.shown;
}

export function render({ renderer, scene, camera, target, copy }) {
  renderer.setRenderTarget(target);
  renderer.render(scene, camera);
  renderer.setRenderTarget(null);
  renderer.render(copy, camera);
}
