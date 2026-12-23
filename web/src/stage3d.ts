/** Draws a [Stage] (a model, the engine or the memory palace) with Three.js. */

import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { RoomEnvironment } from "three/examples/jsm/environments/RoomEnvironment.js";
import type { Stage } from "./engine/mnemo.js";
import type { StageInfo } from "./types";

const GLOW = new THREE.Color(1.0, 0.55, 0.18);

export class Stage3D {
  readonly info: StageInfo;
  running = false;
  slow = false;
  cut = false;
  onPick: (part: number | null) => void = () => {};
  /** Called a few times a second while it runs. */
  onTick: () => void = () => {};
  private renderer: THREE.WebGLRenderer;
  private scene = new THREE.Scene();
  private camera = new THREE.PerspectiveCamera(35, 1, 0.01, 1000);
  private controls: OrbitControls;
  private meshes: THREE.Mesh<THREE.BufferGeometry, THREE.MeshPhysicalMaterial>[] = [];
  private planes: THREE.Plane[] = [];
  private floor: THREE.Mesh;
  private key: THREE.DirectionalLight;
  private env: THREE.Texture;
  private frame = 0;
  private last = 0;
  private ticked = 0;
  private dirty = true;
  private picked: number | null = null;
  private size: ResizeObserver;
  private down: [number, number] | null = null;

  constructor(
    private box: HTMLElement,
    private stage: Stage,
  ) {
    this.info = JSON.parse(stage.info());
    this.cut = this.info.startCut;
    const r = (this.renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true }));
    r.setPixelRatio(Math.min(2, devicePixelRatio));
    r.localClippingEnabled = true;
    r.shadowMap.enabled = true;
    r.shadowMap.type = THREE.PCFShadowMap;
    r.toneMapping = THREE.NeutralToneMapping;
    r.toneMappingExposure = 1.05;
    box.appendChild(r.domElement);

    const pmrem = new THREE.PMREMGenerator(r);
    this.env = pmrem.fromScene(new RoomEnvironment(), 0.04).texture;
    pmrem.dispose();
    this.scene.environment = this.env;
    this.scene.environmentIntensity = 0.95;
    this.key = new THREE.DirectionalLight(0xfff4e6, 2.6);
    this.key.castShadow = true;
    this.key.shadow.mapSize.set(2048, 2048);
    this.key.shadow.normalBias = 0.02;
    this.scene.add(this.key, this.key.target);
    const rim = new THREE.DirectionalLight(0xbfd4ff, 1.4);
    rim.position.set(-3, 2, -4);
    this.scene.add(rim);
    this.floor = new THREE.Mesh(new THREE.PlaneGeometry(1, 1), new THREE.ShadowMaterial({ opacity: 0.28 }));
    this.floor.rotation.x = -Math.PI / 2;
    this.floor.receiveShadow = true;
    this.scene.add(this.floor);

    this.controls = new OrbitControls(this.camera, r.domElement);
    this.controls.enableDamping = true;
    this.controls.dampingFactor = 0.12;
    this.controls.addEventListener("change", () => (this.dirty = true));

    this.build();
    this.place();
    this.frameAll();

    r.domElement.addEventListener("pointerdown", (e) => (this.down = [e.clientX, e.clientY]));
    r.domElement.addEventListener("pointerup", (e) => {
      const d = this.down;
      this.down = null;
      if (d && Math.hypot(e.clientX - d[0], e.clientY - d[1]) < 5) this.click(e);
    });
    this.size = new ResizeObserver(() => this.fit());
    this.size.observe(box);
    this.fit();
    this.last = performance.now();
    this.loop();
  }

  private build() {
    for (const m of this.meshes) {
      this.scene.remove(m);
      m.geometry.dispose();
      m.material.dispose();
    }
    this.meshes = [];
    this.planes = [];
    this.info.parts.forEach((p, i) => {
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.BufferAttribute(this.stage.positions(i), 3));
      g.setAttribute("normal", new THREE.BufferAttribute(this.stage.normals(i), 3));
      g.setAttribute("color", new THREE.BufferAttribute(this.stage.colours(i), 3));
      g.setIndex(new THREE.BufferAttribute(this.stage.indices(i), 1));
      const m = new THREE.MeshPhysicalMaterial({
        vertexColors: true,
        metalness: p.metal,
        roughness: Math.max(0.08, p.rough),
        emissive: GLOW,
        emissiveIntensity: 0,
      });
      // Looking into a cut-open part, its inside is painted as a flat, solid cut face.
      const face = this.info.note === null ? "vec3(0.72, 0.09, 0.045)" : "mix(diffuseColor.rgb, vec3(1.0), 0.2)";
      m.onBeforeCompile = (sh) => {
        const after = (chunk: string, code: string) => {
          sh.fragmentShader = sh.fragmentShader.replace(`#include <${chunk}>`, `#include <${chunk}>\n${code}`);
        };
        after("color_fragment", `if (!gl_FrontFacing) diffuseColor.rgb = ${face};`);
        after("roughnessmap_fragment", "if (!gl_FrontFacing) roughnessFactor = 0.85;");
        after("metalnessmap_fragment", "if (!gl_FrontFacing) metalnessFactor = 0.0;");
        after("normal_fragment_maps", "if (!gl_FrontFacing) normal = normalize((viewMatrix * vec4(0.0, 0.0, 1.0, 0.0)).xyz);");
      };
      m.customProgramCacheKey = () => face;
      const mesh = new THREE.Mesh(g, m);
      mesh.matrixAutoUpdate = false;
      mesh.castShadow = mesh.receiveShadow = true;
      this.meshes.push(mesh);
      this.planes.push(new THREE.Plane(new THREE.Vector3(0, 0, -1), 0));
      this.scene.add(mesh);
    });
    this.applyCut();
  }

  private applyCut() {
    this.meshes.forEach((m, i) => {
      const cut = this.cut && this.info.parts[i].cut;
      m.material.clippingPlanes = cut ? [this.planes[i]] : [];
      m.material.side = cut ? THREE.DoubleSide : THREE.FrontSide;
      m.material.clipShadows = true;
      m.material.needsUpdate = true;
    });
    this.dirty = true;
  }

  /** Puts every part where the engine says it is now. */
  private place() {
    const at = this.stage.matrices();
    const states = this.stage.states();
    this.meshes.forEach((m, i) => {
      m.matrix.fromArray(at, i * 16);
      m.matrixWorldNeedsUpdate = true;
      const glow = states[i * 2];
      m.visible = glow >= 0;
      m.castShadow = glow <= 0;
      m.material.emissiveIntensity = i === this.picked ? 0.22 : Math.max(0, glow) * 3;
      m.material.emissive.set(i === this.picked ? 0x6f9fd8 : GLOW);
      this.planes[i].constant = states[i * 2 + 1];
    });
    this.dirty = true;
  }

  private bounds(of?: (part: number) => boolean): THREE.Box3 {
    const box = new THREE.Box3();
    this.scene.updateMatrixWorld();
    this.meshes.forEach((m, i) => {
      if (m.visible && (!of || of(i))) box.expandByObject(m);
    });
    return box;
  }

  /** Looks at everything (or some parts) from the model's own angle, or keeps this one. */
  frameAll(keepAngle = false, of?: (part: number) => boolean, room = 1) {
    const box = this.bounds(of);
    if (box.isEmpty()) return;
    const ball = box.getBoundingSphere(new THREE.Sphere());
    const [yaw, pitch] = this.info.view ?? [0.6, 0.4];
    const dir = keepAngle
      ? this.camera.position.clone().sub(this.controls.target).normalize()
      : new THREE.Vector3(Math.sin(yaw) * Math.cos(pitch), Math.sin(pitch), Math.cos(yaw) * Math.cos(pitch));
    const half = THREE.MathUtils.degToRad(this.camera.fov / 2);
    const narrow = Math.min(1, this.camera.aspect);
    const far = (ball.radius / Math.sin(half) / narrow) * 0.92 * room;
    this.controls.target.copy(ball.center);
    this.camera.position.copy(ball.center).addScaledVector(dir, far);
    this.controls.minDistance = ball.radius * 0.4;
    this.controls.maxDistance = far * 4;
    const all = of ? this.bounds() : box;
    const whole = all.getBoundingSphere(new THREE.Sphere());
    this.camera.near = Math.max(0.01, far / 200);
    this.camera.far = far * 6 + whole.radius * 4;
    this.camera.updateProjectionMatrix();
    this.key.position.copy(whole.center).add(new THREE.Vector3(2.2, 4, 2.6).normalize().multiplyScalar(whole.radius * 3));
    this.key.target.position.copy(whole.center);
    const s = this.key.shadow.camera;
    s.left = s.bottom = -whole.radius * 1.3;
    s.right = s.top = whole.radius * 1.3;
    s.near = whole.radius * 0.5;
    s.far = whole.radius * 6;
    s.updateProjectionMatrix();
    this.floor.position.set(whole.center.x, all.min.y - whole.radius * 0.002, whole.center.z);
    this.floor.scale.setScalar(whole.radius * 8);
    this.controls.update();
    this.dirty = true;
  }

  private fit() {
    const { clientWidth: w, clientHeight: h } = this.box;
    if (!w || !h) return;
    const first = this.camera.aspect === 1;
    this.renderer.setSize(w, h);
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    if (first) this.frameAll();
    this.dirty = true;
  }

  private click(e: PointerEvent) {
    const r = this.renderer.domElement.getBoundingClientRect();
    const at = new THREE.Vector2(((e.clientX - r.left) / r.width) * 2 - 1, 1 - ((e.clientY - r.top) / r.height) * 2);
    const ray = new THREE.Raycaster();
    ray.setFromCamera(at, this.camera);
    const hit = ray.intersectObjects(this.meshes.filter((m) => m.visible)).find((h) => {
      const i = this.meshes.indexOf(h.object as (typeof this.meshes)[number]);
      return !(this.cut && this.info.parts[i].cut && h.point.z > this.planes[i].constant);
    });
    const part = hit ? this.meshes.indexOf(hit.object as (typeof this.meshes)[number]) : null;
    this.pick(part);
    this.onPick(part);
  }

  pick(part: number | null) {
    this.picked = part;
    this.place();
  }

  explode(t: number) {
    this.stage.explode(t);
    this.place();
    this.frameAll(true);
  }

  setCut(on: boolean) {
    this.cut = on;
    this.applyCut();
  }

  setSlider(name: string, value: number) {
    if (this.stage.set(name, value)) {
      // Its parts were made again; the sliders are as they were.
      (this.info as StageInfo).parts = (JSON.parse(this.stage.info()) as StageInfo).parts;
      this.build();
    }
    this.place();
  }

  reset() {
    this.running = false;
    this.stage.reset();
    this.place();
  }

  /** Knocks a part away from the viewer. */
  nudge(part: number) {
    const d = this.camera.position.clone().sub(this.controls.target).setY(0).normalize();
    this.running = true;
    this.stage.nudge(part, -d.x, 0.12, -d.z);
  }

  speed(part: number): number | undefined {
    return this.stage.speed(part);
  }

  private loop = () => {
    this.frame = requestAnimationFrame(this.loop);
    const now = performance.now();
    const dt = Math.min(0.1, (now - this.last) / 1000);
    this.last = now;
    if (this.running) {
      this.stage.step(dt * (this.slow ? 0.2 : 1));
      this.place();
      if (now - this.ticked > 200) {
        this.ticked = now;
        this.onTick();
      }
    }
    this.controls.update();
    if (this.dirty) {
      this.dirty = false;
      this.renderer.render(this.scene, this.camera);
    }
  };

  close() {
    cancelAnimationFrame(this.frame);
    this.size.disconnect();
    this.controls.dispose();
    for (const m of this.meshes) {
      m.geometry.dispose();
      m.material.dispose();
    }
    this.env.dispose();
    this.renderer.dispose();
    this.renderer.forceContextLoss();
    this.renderer.domElement.remove();
    this.stage.free();
  }
}
