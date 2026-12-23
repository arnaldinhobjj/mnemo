/**
 * Mnemo in a VR headset, through the browser's WebXR (made for Meta Quest; nothing in it is
 * Quest's alone). One press does everything, so controllers, bare hands and gaze all work:
 * press on the floor to go there, on a thing to look at it, on a button to press it.
 *
 * Everything the learner carries (head, hands, panel) is in the rig, in metres. The model
 * keeps its own units and never moves: the rig moves through it, and its scale is how many of
 * those units one metre is. So making a model bigger is making the learner smaller.
 */

import * as THREE from "three";
import { act, call } from "./engine";
import { html } from "./md";
import type { Stage3D } from "./stage3d";
import type { House } from "./types";

const UP = new THREE.Vector3(0, 1, 0);
const INK = "#f1f2f3", QUIET = "#a6aab0", PAGE = "#1c1d1f", RAISED = "#34373a", LINE = "#4a4e52", MAIN = "#e9ebed";
const FONT = '"Hanken Grotesk Variable", system-ui, sans-serif';

type Choice = { label: string; main?: boolean; run: () => void };
type Words = { title: string; text?: string; rows: { label?: string; choices: Choice[] }[] };

/** Markdown as plain lines of words. */
function plain(md: string): string[] {
  const doc = new DOMParser().parseFromString(html(md), "text/html");
  const blocks = [...doc.querySelectorAll("p, li, h1, h2, h3, h4, h5, h6, pre, tr")].filter(
    (b) => !b.querySelector("p, li, pre"),
  );
  return blocks
    .map((b) => (b.closest("li") ? "• " : "") + (b.textContent ?? "").replace(/\s+/g, " ").trim())
    .filter((t) => t && t !== "•");
}

function wrap(ctx: CanvasRenderingContext2D, text: string, width: number): string[] {
  const lines: string[] = [];
  let line = "";
  for (const word of text.split(" ")) {
    const next = line ? `${line} ${word}` : word;
    if (line && ctx.measureText(next).width > width) {
      lines.push(line);
      line = word;
    } else line = next;
  }
  if (line) lines.push(line);
  return lines;
}

/** A flat picture drawn over everything, so that no wall ever hides it. */
class Card {
  readonly mesh = new THREE.Mesh(
    new THREE.PlaneGeometry(1, 1),
    new THREE.MeshBasicMaterial({ transparent: true, depthTest: false, depthWrite: false, toneMapped: false }),
  );
  protected canvas = document.createElement("canvas");
  protected ctx = this.canvas.getContext("2d")!;

  constructor(order: number) {
    this.mesh.renderOrder = order;
    this.mesh.visible = false;
  }

  /** Resizes the canvas (which clears it) and starts a rounded card on it. */
  protected paper(w: number, h: number, round: number) {
    const m = this.mesh.material;
    if (this.canvas.width !== w || this.canvas.height !== h || !m.map) {
      m.map?.dispose();
      [this.canvas.width, this.canvas.height] = [w, h];
      m.map = new THREE.CanvasTexture(this.canvas);
      m.map.colorSpace = THREE.SRGBColorSpace;
      m.map.anisotropy = 4;
      m.needsUpdate = true;
    }
    this.ctx.clearRect(0, 0, w, h);
    this.box(0, 0, w, h, round, PAGE);
    m.map.needsUpdate = true;
  }

  protected box(x: number, y: number, w: number, h: number, r: number, fill: string) {
    this.ctx.fillStyle = fill;
    this.ctx.beginPath();
    this.ctx.roundRect(x, y, w, h, r);
    this.ctx.fill();
  }

  dispose() {
    this.mesh.geometry.dispose();
    this.mesh.material.map?.dispose();
    this.mesh.material.dispose();
  }
}

/** A few words at the end of a pointer. */
class Label extends Card {
  private said = "";
  say(text: string) {
    if (text === this.said) return;
    this.said = text;
    const font = `500 44px ${FONT}`;
    this.ctx.font = font;
    const lines = wrap(this.ctx, text, 620).slice(0, 3);
    const w = Math.ceil(Math.max(...lines.map((l) => this.ctx.measureText(l).width))) + 56;
    this.paper(w, lines.length * 54 + 36, 20);
    this.ctx.font = font;
    this.ctx.fillStyle = INK;
    this.ctx.textBaseline = "middle";
    lines.forEach((l, i) => this.ctx.fillText(l, 28, 18 + 54 * (i + 0.5)));
    this.mesh.scale.set(w / 1000, (lines.length * 54 + 36) / 1000, 1);
  }
}

const WIDE = 1024, PAD = 52, LINES = 17;

/** Words and buttons to point at. */
class Panel extends Card {
  private words: Words | null = null;
  private page = 0;
  private spots: { x: number; y: number; w: number; h: number; choice: Choice }[] = [];
  private over: Choice | null = null;

  show(words: Words) {
    this.words = words;
    this.page = 0;
    this.over = null;
    this.mesh.visible = true;
    this.draw();
  }

  hide() {
    this.mesh.visible = false;
  }

  /** The button at a point of the panel, lit up when `light`. */
  at(uv: THREE.Vector2 | undefined): Choice | null {
    const [x, y] = uv ? [uv.x * WIDE, (1 - uv.y) * this.canvas.height] : [-1, -1];
    return this.spots.find((s) => x >= s.x && x <= s.x + s.w && y >= s.y && y <= s.y + s.h)?.choice ?? null;
  }

  light(choice: Choice | null) {
    if (choice === this.over) return;
    this.over = choice;
    this.draw();
  }

  /** What the buttons say, for tests and for anyone reading along on the computer. */
  get said() {
    if (!this.mesh.visible || !this.words) return null;
    return {
      title: this.words.title,
      text: this.words.text ?? "",
      buttons: this.spots.map((s) => ({
        label: s.choice.label,
        u: (s.x + s.w / 2) / WIDE,
        v: 1 - (s.y + s.h / 2) / this.canvas.height,
      })),
    };
  }

  private draw() {
    const { ctx, words } = this;
    if (!words) return;
    const inside = WIDE - PAD * 2;
    const [big, body, small] = [`600 50px ${FONT}`, `400 36px ${FONT}`, `500 34px ${FONT}`];
    ctx.font = big;
    const title = wrap(ctx, words.title, inside);
    ctx.font = body;
    const all = plain(words.text ?? "").flatMap((p, i) => [...(i ? [""] : []), ...wrap(ctx, p, inside)]);
    const pages = Math.max(1, Math.ceil(all.length / LINES));
    const text = all.slice(this.page * LINES, (this.page + 1) * LINES);
    const more: Choice = {
      label: this.page + 1 < pages ? "Read on" : "Back to the start",
      run: () => {
        this.page = (this.page + 1) % pages;
        this.draw();
      },
    };
    const rows = [...(pages > 1 ? [{ choices: [more] }] : []), ...words.rows] as Words["rows"];

    // Where every button goes, before the card's height is known.
    ctx.font = small;
    const tall = 78, gap = 16;
    let y = PAD + title.length * 60 + (text.length ? 14 : 0);
    const textY = y;
    y += text.reduce((h, l) => h + (l ? 48 : 22), 0) + (rows.length ? 30 : 0);
    const names: [string, number][] = [];
    this.spots = [];
    for (const row of rows) {
      let x = PAD;
      const widths = row.choices.map((c) => ctx.measureText(c.label).width + 56);
      if (row.label) {
        names.push([row.label, y + tall / 2]);
        x = WIDE - PAD - widths.reduce((a, b) => a + b + gap, -gap);
      }
      row.choices.forEach((choice, i) => {
        if (x > PAD && x + widths[i] > WIDE - PAD) {
          x = PAD;
          y += tall + gap;
        }
        this.spots.push({ x, y, w: widths[i], h: tall, choice });
        x += widths[i] + gap;
      });
      y += tall + gap;
    }
    const h = Math.ceil(y - (rows.length ? gap : 0) + PAD);

    this.paper(WIDE, h, 36);
    ctx.textBaseline = "middle";
    ctx.fillStyle = INK;
    ctx.font = big;
    title.forEach((l, i) => ctx.fillText(l, PAD, PAD + 60 * (i + 0.45)));
    ctx.font = body;
    ctx.fillStyle = "#d4d6d9";
    let at = textY;
    for (const l of text) {
      ctx.fillText(l, PAD, at + 24);
      at += l ? 48 : 22;
    }
    ctx.font = small;
    ctx.fillStyle = QUIET;
    for (const [name, mid] of names) ctx.fillText(name, PAD, mid);
    for (const s of this.spots) {
      const lit = s.choice === this.over;
      this.box(s.x, s.y, s.w, s.h, 16, s.choice.main ? (lit ? "#ffffff" : MAIN) : lit ? LINE : RAISED);
      ctx.fillStyle = s.choice.main ? "#141516" : INK;
      ctx.fillText(s.choice.label, s.x + 28, s.y + s.h / 2 + 2);
    }
    const wide = 0.78;
    this.mesh.scale.set(wide, (wide * h) / WIDE, 1);
  }
}

type Aim =
  | { on: "panel"; choice: Choice | null; far: number }
  | { on: "part"; part: number; point: THREE.Vector3; normal: THREE.Vector3; far: number }
  | { on: "ground"; point: THREE.Vector3; far: number }
  | { on: "nothing"; far: number };

class Pointer {
  readonly line: THREE.Line<THREE.BufferGeometry, THREE.LineBasicMaterial>;
  readonly dot: THREE.Mesh<THREE.SphereGeometry, THREE.MeshBasicMaterial>;
  here = false;
  /** Gaze and pinch: there is no steady beam to draw. */
  beam = false;
  aim: Aim = { on: "nothing", far: 3 };
  pressed: Aim | null = null;
  /** The thumbstick was already pushed. */
  pushed = false;
  source: XRInputSource | null = null;

  constructor(
    readonly ray: THREE.XRTargetRaySpace,
    readonly grip: THREE.XRGripSpace,
    readonly hand: THREE.XRHandSpace,
  ) {
    const over = { depthTest: false, transparent: true, toneMapped: false };
    this.line = new THREE.Line(
      new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(), new THREE.Vector3(0, 0, -1)]),
      new THREE.LineBasicMaterial({ color: MAIN, opacity: 0.55, ...over }),
    );
    this.dot = new THREE.Mesh(new THREE.SphereGeometry(0.008, 16, 12), new THREE.MeshBasicMaterial({ color: "#ffffff", ...over }));
    this.line.renderOrder = this.dot.renderOrder = 30;
    this.line.frustumCulled = false;
    this.line.visible = this.dot.visible = false;
    ray.add(this.line, this.dot);
  }
}

/** The learner in the headset: where they are, what they point at, and what they are told. */
class Headset {
  readonly rig = new THREE.Group();
  readonly panel = new Panel(20);
  readonly pointers: Pointer[];
  /** What to do each frame, once the headset knows where the learner's head is. */
  each: (dt: number) => void = () => {};
  begin: () => void = () => {};
  pressed: (p: Pointer, aim: Aim) => void = () => {};
  released: (p: Pointer, start: Aim) => void = () => {};
  /** The words for a part being pointed at. */
  name: (part: number) => string | null = () => null;
  stick: (x: number, y: number) => void = () => {};
  aimed: (aim: Aim) => void = () => {};
  /** How high the ground all round is, when there is some. */
  ground: number | null = null;
  private label = new Label(25);
  private lids = new THREE.Mesh(
    new THREE.SphereGeometry(0.25, 16, 12),
    new THREE.MeshBasicMaterial({ color: "#000", side: THREE.BackSide, transparent: true, depthTest: false, depthWrite: false }),
  );
  private shut: { then: () => void } | null = null;
  private dark = 1;
  private drawn = 0;
  private turn = 0;
  private caster = new THREE.Raycaster();
  private joints: THREE.InstancedMesh;
  private made: { dispose(): void }[] = [];

  constructor(
    private session: XRSession,
    readonly stage: Stage3D,
  ) {
    const xr = stage.renderer.xr;
    const wand = new THREE.CapsuleGeometry(0.016, 0.09, 6, 16).rotateX(Math.PI / 2.6).translate(0, -0.01, 0.03);
    const matte = new THREE.MeshStandardMaterial({ color: "#3a3d41", roughness: 0.6 });
    this.joints = new THREE.InstancedMesh(new THREE.SphereGeometry(1, 12, 10), matte, 50);
    this.joints.frustumCulled = false;
    this.joints.count = 0;
    this.made.push(wand, matte, this.joints, this.joints.geometry);
    this.pointers = [0, 1].map((i) => {
      const p = new Pointer(xr.getController(i), xr.getControllerGrip(i), xr.getHand(i));
      const held = new THREE.Mesh(wand, matte);
      p.grip.add(held);
      const on = {
        connected: (e: { data: XRInputSource }) => {
          p.source = e.data;
          p.here = e.data.targetRayMode !== "screen";
          p.beam = e.data.targetRayMode === "tracked-pointer";
          held.visible = p.beam && !e.data.hand;
        },
        disconnected: () => {
          p.here = p.beam = false;
          p.source = p.pressed = null;
          held.visible = false;
        },
        selectstart: () => {
          p.aim = p.pressed = this.look(p);
          if (p.aim.on !== "panel") this.pressed(p, p.aim);
        },
        selectend: () => {
          const start = p.pressed;
          p.pressed = null;
          if (!start) return;
          if (start.on !== "panel") return this.released(p, start);
          const end = this.look(p);
          // A pinch wobbles, so what counts is the button it began on.
          if (start.choice && end.on === "panel") start.choice.run();
        },
      };
      for (const [name, run] of Object.entries(on)) p.ray.addEventListener(name as "connected", run as never);
      this.made.push({
        dispose: () => {
          for (const [name, run] of Object.entries(on)) p.ray.removeEventListener(name as "connected", run as never);
          p.ray.clear();
          p.grip.clear();
        },
      });
      this.rig.add(p.ray, p.grip, p.hand);
      return p;
    });
    this.lids.renderOrder = 40;
    this.rig.add(this.panel.mesh, this.label.mesh, this.lids, this.joints);
  }

  async run() {
    try {
      await this.stage.present(this.session, this.rig, (dt) => this.frame(dt));
    } finally {
      this.panel.dispose();
      this.label.dispose();
      this.made.forEach((m) => m.dispose());
    }
  }

  leave = () => void this.session.end().catch(() => {});

  /** The learner's head in the rig: its place, and which way it faces. */
  get head() {
    const c = this.stage.camera;
    const f = new THREE.Vector3(0, 0, -1).applyQuaternion(c.quaternion);
    return { at: c.position.clone(), yaw: Math.atan2(-f.x, -f.z) };
  }

  /** The head's place in the model's space. */
  get eye() {
    return this.head.at.applyMatrix4(this.rig.matrixWorld);
  }

  /** Closes the eyes for a moment while something jumps: being moved about makes people sick. */
  blink(then: () => void) {
    const waiting = this.shut;
    this.shut = { then: () => (waiting?.then(), then()) };
  }

  /** Stands the learner at a place in the model, facing another, or as they were. */
  stand(at: THREE.Vector3, facing?: THREE.Vector3) {
    const { rig, head } = this;
    if (facing) {
      const d = facing.clone().sub(at);
      rig.rotation.y = Math.atan2(-d.x, -d.z) - head.yaw;
    }
    const feet = new THREE.Vector3(head.at.x, 0, head.at.z).applyAxisAngle(UP, rig.rotation.y);
    rig.position.copy(at).addScaledVector(feet, -rig.scale.x);
    rig.updateMatrixWorld(true);
  }

  /** Opens the panel: `side` is the turn from straight ahead, in degrees to the left. */
  tell(words: Words, side?: number) {
    const moved = side !== undefined || !this.panel.mesh.visible;
    this.panel.show(words);
    if (!moved) return;
    const { at, yaw } = this.head;
    const a = yaw + THREE.MathUtils.degToRad(side ?? 0);
    const m = this.panel.mesh;
    m.position.set(at.x - Math.sin(a) * 1.05, at.y - 0.08, at.z - Math.cos(a) * 1.05);
    m.rotation.set(0, a, 0);
    m.updateMatrixWorld(true);
  }

  private look(p: Pointer): Aim {
    this.rig.updateMatrixWorld(true);
    const ray = this.caster.ray;
    ray.origin.setFromMatrixPosition(p.ray.matrixWorld);
    ray.direction.set(0, 0, -1).transformDirection(p.ray.matrixWorld);
    const metre = this.rig.scale.x;
    if (this.panel.mesh.visible) {
      const h = this.caster.intersectObject(this.panel.mesh, false)[0];
      if (h) return { on: "panel", choice: this.panel.at(h.uv), far: h.distance / metre };
    }
    const h = this.stage.hit(this.caster);
    if (h) return { on: "part", ...h, far: h.point.distanceTo(ray.origin) / metre };
    const down = this.ground === null || ray.direction.y >= 0 ? Infinity : (this.ground - ray.origin.y) / ray.direction.y;
    return down < 30 * metre
      ? { on: "ground", point: ray.at(down, new THREE.Vector3()), far: down / metre }
      : { on: "nothing", far: 3 };
  }

  private frame(dt: number) {
    // The first picture is only to learn where the head is.
    this.drawn++;
    if (this.drawn === 3) this.begin();
    this.lids.position.copy(this.stage.camera.position);
    if (this.shut) {
      this.dark = Math.min(1, this.dark + dt / 0.09);
      if (this.dark === 1) {
        const { then } = this.shut;
        this.shut = null;
        then();
      }
    } else if (this.drawn > 3) this.dark = Math.max(0, this.dark - dt / 0.18);
    this.lids.material.opacity = this.dark;
    this.lids.visible = this.dark > 0;
    if (this.drawn < 3) return;

    // Looking along a beam costs time, so the two take turns.
    this.turn = 1 - this.turn;
    const p = this.pointers[this.turn];
    if (p.here && p.beam) p.aim = this.look(p);
    let lit: Choice | null = null;
    let tip: { aim: Aim; words: string } | null = null;
    for (const q of this.pointers) {
      const show = q.here && q.beam;
      q.line.visible = show;
      q.dot.visible = show && q.aim.on !== "nothing";
      if (!show) continue;
      q.line.scale.z = q.aim.far;
      q.dot.position.z = -q.aim.far;
      if (q.aim.on === "panel") lit ??= q.aim.choice;
      if (q.aim.on === "part" && !q.pressed) {
        const words = this.name(q.aim.part);
        if (words) tip ??= { aim: q.aim, words };
      }
      this.sticks(q);
    }
    this.panel.light(lit);
    this.aimed(p.aim);
    this.label.mesh.visible = !!tip;
    if (tip && tip.aim.on === "part") {
      this.label.say(tip.words);
      const m = this.label.mesh;
      const size = Math.max(0.4, tip.aim.far * 0.55);
      m.position.copy(this.rig.worldToLocal(tip.aim.point.clone())).y += 0.07 * size + 0.05;
      m.scale.set((m.material.map!.image as HTMLCanvasElement).width / 1000, (m.material.map!.image as HTMLCanvasElement).height / 1000, 1).multiplyScalar(size);
      m.quaternion.copy(this.stage.camera.quaternion);
    }
    this.fingers();
    this.each(dt);
  }

  /** One push of a thumbstick is one step or turn. */
  private sticks(p: Pointer) {
    const axes = p.source?.gamepad?.axes;
    if (!axes || axes.length < 4) return;
    const [x, y] = [axes[2], axes[3]];
    const far = Math.max(Math.abs(x), Math.abs(y));
    if (p.pushed) p.pushed = far > 0.4;
    else if (far > 0.75) {
      p.pushed = true;
      if (Math.abs(x) > Math.abs(y)) this.stick(Math.sign(x), 0);
      else this.stick(0, Math.sign(y));
    }
  }

  private fingers() {
    let n = 0;
    const m = new THREE.Matrix4();
    for (const p of this.pointers) {
      if (!p.source?.hand) continue;
      for (const j of Object.values(p.hand.joints)) {
        if (!j?.visible || n >= 50) continue;
        const r = j.jointRadius ?? 0.008;
        this.joints.setMatrixAt(n++, m.copy(j.matrix).scale(new THREE.Vector3(r, r, r)));
      }
    }
    this.joints.count = n;
    if (n) this.joints.instanceMatrix.needsUpdate = true;
  }
}

/** Fades from one colour at the feet to another overhead. */
function sky(top: string, middle: string, bottom: string): THREE.Texture {
  const c = document.createElement("canvas");
  [c.width, c.height] = [4, 256];
  const x = c.getContext("2d")!;
  const g = x.createLinearGradient(0, 0, 0, 256);
  g.addColorStop(0, top);
  g.addColorStop(0.5, middle);
  g.addColorStop(0.52, bottom);
  g.addColorStop(1, bottom);
  x.fillStyle = g;
  x.fillRect(0, 0, 4, 256);
  const t = new THREE.CanvasTexture(c);
  t.colorSpace = THREE.SRGBColorSpace;
  t.mapping = THREE.EquirectangularReflectionMapping;
  return t;
}

/** What a browser test may look at: nothing here is used by the page. */
declare global {
  interface Window {
    mnemoVr?: {
      said: () => Panel["said"];
      /** The panel's buttons, and any part's middle, in metres from where the learner stands. */
      button: (label: string) => number[] | null;
      part: (i: number) => number[];
      eye: () => number[];
      size: () => number;
    };
  }
}

function watch(h: Headset) {
  window.mnemoVr = {
    said: () => h.panel.said,
    button: (label) => {
      const b = h.panel.said?.buttons.find((b) => b.label === label);
      return b ? new THREE.Vector3(b.u - 0.5, b.v - 0.5, 0).applyMatrix4(h.panel.mesh.matrix).toArray() : null;
    },
    part: (i) => h.rig.worldToLocal(h.stage.bounds((p) => p === i).getCenter(new THREE.Vector3())).toArray(),
    eye: () => h.eye.toArray(),
    size: () => h.rig.scale.x,
  };
}

// ---- The memory palace --------------------------------------------------------------------

/** The palace is built in decimetres, so this is life size. */
const LIFE = 10;
/** Just under the lawns. */
const GROUND = -1.05;

export async function walkPalace(session: XRSession, stage: Stage3D, first: number) {
  const h = new Headset(session, stage);
  watch(h);
  const { parts, floors } = stage.info;
  const [storey, slab] = floors ?? [28, 1.5];
  const read = () => call<{ houses: House[]; due: [number, number][] }>("palace");
  let { houses } = read();
  const thing = (part: number) => {
    const p = parts[part];
    return p.house === null || p.item === null ? null : houses[p.house]?.items[p.item];
  };
  const partOf = (house: number, item: number) => parts.findIndex((p) => p.house === house && p.item === item);
  const boxes = parts.map((_, i) => stage.bounds((q) => q === i));
  /** Objects whose meaning has been shown, or that the learner has just marked. */
  const told = new Set<string>();
  /** What "Next" goes to. */
  let ahead: [number, number][] = [];

  h.rig.scale.setScalar(LIFE);
  const ground = new THREE.Mesh(
    new THREE.CircleGeometry(4000, 64).rotateX(-Math.PI / 2),
    new THREE.MeshStandardMaterial({ color: "#7d8b78", roughness: 1 }),
  );
  ground.position.y = h.ground = GROUND;
  ground.receiveShadow = true;
  const air = sky("#7f9fbd", "#dfe6e8", "#a9b3a6");
  const ring = new THREE.Mesh(
    new THREE.RingGeometry(1.9, 2.5, 40).rotateX(-Math.PI / 2),
    new THREE.MeshBasicMaterial({ color: "#ffffff", transparent: true, opacity: 0.9, depthTest: false, toneMapped: false }),
  );
  ring.renderOrder = 15;
  ring.visible = false;
  stage.scene.add(ground, ring);
  stage.scene.background = air;
  stage.floor.visible = false;
  // At life size, paint that shines like a toy's looks wet.
  for (const m of stage.painted()) m.roughness = Math.max(m.roughness, 0.8);
  // Each house's name on the sign by its path.
  const signs = houses.map((house, k) => {
    const s = new Label(0);
    s.say(house.topic);
    s.mesh.visible = true;
    s.mesh.material.depthTest = true;
    const { x, y } = s.mesh.scale;
    s.mesh.scale.multiplyScalar(Math.min(10.4 / x, 3.5 / y));
    s.mesh.position.set(...stage.info.signs[k]);
    stage.scene.add(s.mesh);
    return s;
  });
  // Nothing moves here, so one drawing of the shadows does.
  stage.renderer.shadowMap.autoUpdate = false;
  stage.renderer.shadowMap.needsUpdate = true;

  /** Whether someone can stand here: on a lawn or a floor, not on or in an object. */
  const free = (at: THREE.Vector3, normal: THREE.Vector3) => {
    const up = (at.y - slab) / storey;
    const floor = at.y < 0.8 || Math.abs(up - Math.round(up)) * storey < 0.3;
    return (
      normal.y > 0.7 &&
      floor &&
      !boxes.some((b, i) => parts[i].item !== null && b.max.y > at.y + 0.5 && b.min.y < at.y + 5 &&
        at.x > b.min.x - 1.5 && at.x < b.max.x + 1.5 && at.z > b.min.z - 1.5 && at.z < b.max.z + 1.5)
    );
  };
  /** The place on the floor an aim points to, if they can go there. */
  const floorAt = (aim: Aim): THREE.Vector3 | null => {
    if (aim.far > 25) return null;
    if (aim.on === "ground") return aim.point;
    if (aim.on !== "part") return null;
    return parts[aim.part].item === null && free(aim.point, aim.normal) ? aim.point : null;
  };

  const go = ([house, item]: [number, number]) => {
    const part = partOf(house, item);
    if (part < 0) return menu();
    const at = parts[part].stand;
    h.blink(() => {
      if (at) h.stand(new THREE.Vector3(...at), boxes[part].getCenter(new THREE.Vector3()));
      object(house, item, -34);
    });
  };
  const outside = (house: number) => {
    const box = new THREE.Box3();
    parts.forEach((p, i) => p.house === house && box.union(boxes[i]));
    if (box.isEmpty()) return;
    const mid = box.getCenter(new THREE.Vector3());
    h.stand(new THREE.Vector3(mid.x, GROUND, box.max.z + 12), new THREE.Vector3(mid.x, 0, mid.z));
  };
  const close: Choice = { label: "Close", run: () => h.panel.hide() };

  /** An object's card: what it is first, what it stands for once they have tried. */
  const object = (house: number, item: number, side?: number) => {
    const it = houses[house]?.items[item];
    if (!it) return menu();
    const key = `${house}/${item}`;
    const next: Choice | null = ahead.length
      ? { label: ahead.length === 1 ? "The last one" : "Next object", main: true, run: () => go(ahead.shift()!) }
      : null;
    if (it.due && !told.has(key)) {
      return h.tell({
        title: "What does this stand for?",
        text: it.image,
        rows: [{ choices: [{ label: "Show me", main: true, run: () => (told.add(key), object(house, item)) }, close] }],
      }, side);
    }
    const grade = (g: "missed" | "half" | "remembered") => () => {
      act("palaceGrade", { house, item, grade: g });
      const now = read();
      houses = now.houses;
      // A missed one is due again at once: it comes back at the end of the walk.
      if (g === "missed") told.delete(key);
      ahead = [...ahead.filter(([a, b]) => houses[a]?.items[b]?.due), ...(g === "missed" && ahead.length ? [[house, item] as [number, number]] : [])];
      if (ahead.length) return go(ahead.shift()!);
      menu(g === "missed" ? undefined : "That's every object you set out to see.");
    };
    h.tell({
      title: it.title,
      text: `${it.image}\n\n${it.content}`,
      rows: it.due
        ? [{ choices: [
            { label: "I missed it", run: grade("missed") },
            { label: "Partly", run: grade("half") },
            { label: "I remembered it", main: true, run: grade("remembered") },
          ] }]
        : [{ choices: next ? [next, close] : [close] }],
    }, side);
  };

  const menu = (note?: string) => {
    const now = read();
    houses = now.houses;
    const set = (list: [number, number][]) => () => {
      ahead = [...list];
      go(ahead.shift()!);
    };
    const n = now.due.length;
    h.tell({
      title: note ?? "Your memory palace",
      text: "Press on the floor to go there, on an object to look at it, and on a wall or the sky for this menu.",
      rows: [
        { choices: [
          ...(n ? [{ label: n === 1 ? "Revisit 1 object" : `Revisit ${n} objects`, main: true, run: set(now.due) }] : []),
          { label: "Look around", run: close.run },
        ] },
        ...houses.slice(0, 6).map((house, k) => ({
          label: house.topic,
          choices: [
            { label: "Go there", run: () => h.blink(() => { h.panel.hide(); outside(k); }) },
            { label: "Walk through", run: set(house.items.map((_, i) => [k, i])) },
          ],
        })),
        { choices: [{ label: "Leave VR", run: h.leave }] },
      ],
    }, 26);
  };

  h.name = (part) => {
    const it = thing(part);
    if (it) return it.due && !told.has(`${parts[part].house}/${parts[part].item}`) ? it.object : it.title;
    return null;
  };
  h.aimed = (aim) => {
    const at = floorAt(aim);
    ring.visible = !!at;
    if (at) ring.position.copy(at).y += 0.15;
  };
  h.released = (_, start) => {
    if (start.on === "part") {
      const { house, item } = parts[start.part];
      if (house !== null && item !== null) {
        // Close enough to see it well: stay. Else go and stand in front of it.
        ahead = [];
        return start.far < 3.5 ? object(house, item, -34) : go([house, item]);
      }
    }
    const at = floorAt(start);
    // A wall, a roof or the sky: indoors there is no sky to press.
    if (!at) return menu();
    h.blink(() => { h.panel.hide(); h.stand(at); });
  };
  const down = new THREE.Raycaster();
  h.stick = (x, y) => {
    const feet = h.eye;
    feet.y = h.rig.position.y;
    if (x) {
      const { yaw } = h.head;
      const a = h.rig.rotation.y + yaw - (x * Math.PI) / 6;
      return h.blink(() => h.stand(feet, feet.clone().add(new THREE.Vector3(-Math.sin(a), 0, -Math.cos(a)))));
    }
    // One step the way they look, unless something is in the way or there is no floor.
    const a = h.rig.rotation.y + h.head.yaw;
    const way = new THREE.Vector3(Math.sin(a) * y, 0, Math.cos(a) * y);
    down.far = Infinity;
    down.set(feet.clone().setY(feet.y + 5), way);
    const wall = stage.hit(down);
    if (wall && wall.point.distanceTo(down.ray.origin) < 11) return;
    down.set(feet.clone().addScaledVector(way, 8).setY(feet.y + 5), new THREE.Vector3(0, -1, 0));
    const floor = stage.hit(down);
    const to = floor ? (free(floor.point, floor.normal) ? floor.point : null) : down.ray.origin.clone().setY(GROUND);
    if (to) h.blink(() => h.stand(to));
  };
  h.begin = () => {
    outside(Math.min(first, houses.length - 1));
    menu();
  };
  try {
    await h.run();
  } finally {
    delete window.mnemoVr;
    for (const m of [ground, ring]) {
      m.geometry.dispose();
      m.material.dispose();
    }
    signs.forEach((s) => s.dispose());
    air.dispose();
  }
}

// ---- A model ------------------------------------------------------------------------------

/** How big a model is when it appears: its radius, in metres. */
const ARM = 0.36;

export async function holdModel(session: XRSession, stage: Stage3D) {
  const h = new Headset(session, stage);
  watch(h);
  const { info, renderer, scene, floor } = stage;
  const ball = stage.bounds().getBoundingSphere(new THREE.Sphere());
  const radius = Math.max(ball.radius, 1e-6);
  let part: number | null = null;

  const ground = new THREE.Mesh(
    new THREE.CircleGeometry(2.4, 64).rotateX(-Math.PI / 2),
    new THREE.MeshBasicMaterial({ color: "#2b2e31", toneMapped: false }),
  );
  h.rig.add(ground);
  scene.background = new THREE.Color("#141516");
  floor.visible = false;

  /** Puts the model in front of the learner, `size` metres in radius, seen from its own side. */
  const settle = (size: number) => {
    const { at, yaw } = h.head;
    const s = radius / size;
    h.rig.scale.setScalar(s);
    h.rig.rotation.set(0, (info.view?.[0] ?? 0.6) - yaw, 0);
    const local = new THREE.Vector3(at.x, Math.max(at.y - 0.35, size), at.z).addScaledVector(
      new THREE.Vector3(-Math.sin(yaw), 0, -Math.cos(yaw)), Math.max(0.95, size * 1.9));
    h.rig.position.copy(ball.center).sub(local.applyEuler(h.rig.rotation).multiplyScalar(s));
    h.rig.updateMatrixWorld(true);
  };
  /** Grows or shrinks it about its own middle. */
  const resize = (by: number) => {
    const old = h.rig.scale.x;
    const s = THREE.MathUtils.clamp(old / by, radius / 12, radius / 0.05);
    h.rig.position.sub(ball.center).multiplyScalar(s / old).add(ball.center);
    h.rig.scale.setScalar(s);
    h.rig.updateMatrixWorld(true);
  };

  const card = (side?: number) => {
    const p = part === null ? null : info.parts[part];
    const does = (label: string, run: () => void, main = false): Choice => ({ label, main, run: () => (run(), card()) });
    const rows: Words["rows"] = [];
    if (info.canRun) {
      rows.push({ choices: [
        does(stage.running ? "Pause" : "Run", () => (stage.running = !stage.running), true),
        does(stage.slow ? "Normal speed" : "Slow motion", () => (stage.slow = !stage.slow)),
        does("Start again", () => stage.reset()),
      ] });
    }
    const look: Choice[] = [];
    if (info.canCut) look.push(does(stage.cut ? "Close it up" : "Cut it open", () => stage.setCut(!stage.cut)));
    if (info.parts.length > 1) look.push(does(stage.apart ? "Put it together" : "Pull it apart", () => stage.explode(stage.apart ? 0 : 0.7)));
    if (part !== null && p?.moves) look.push(does("Push it", () => stage.nudge(part!, h.eye, ball.center)));
    if (look.length) rows.push({ choices: look });
    for (const s of info.sliders) {
      const v = stage.values[s.name];
      const move = (to: number) => () => stage.setSlider(s.name, THREE.MathUtils.clamp(to, s.min, s.max));
      const step = (s.max - s.min) / 8;
      rows.push({ label: `${s.label}: ${+v.toPrecision(3)}${s.unit && ` ${s.unit}`}`, choices: [does("Less", move(v - step)), does("More", move(v + step))] });
    }
    rows.push({ choices: [
      { label: "Bigger", run: () => resize(1.4) },
      { label: "Smaller", run: () => resize(1 / 1.4) },
      { label: "Bring it back", run: () => h.blink(() => { settle(ARM); card(34); }) },
      { label: "Leave VR", run: h.leave },
    ] });
    h.tell({
      title: p?.name ?? info.title,
      text: p?.note || (p ? "" : "Press and hold to pick it up. Hold with both hands to stretch it. Press a part to read about it."),
      rows,
    }, side);
  };

  // Holding it: the point under each hand stays under that hand.
  let held: Pointer[] = [];
  let hold = new THREE.Matrix4();
  let from = new THREE.Vector3();
  const between = () => new THREE.Vector3().subVectors(held[1].ray.position, held[0].ray.position);
  const hands = () => {
    if (held.length < 2) return held[0].ray.matrix.clone();
    const d = between();
    return new THREE.Matrix4().compose(
      held[0].ray.position.clone().addScaledVector(d, 0.5),
      new THREE.Quaternion().setFromUnitVectors(from.clone().normalize(), d.clone().normalize()),
      new THREE.Vector3().setScalar(Math.max(0.02, d.length()) / Math.max(0.02, from.length())),
    );
  };
  const take = () => {
    if (!held.length) return;
    if (held.length > 1) from = between();
    h.rig.updateMatrix();
    hold = h.rig.matrix.clone().multiply(hands());
  };
  const began = new Map<Pointer, THREE.Vector3>();
  h.pressed = (p) => {
    began.set(p, p.ray.position.clone());
    held = [...held.filter((q) => q !== p), p];
    take();
  };
  h.released = (p, start) => {
    held = held.filter((q) => q !== p);
    take();
    // Moved at all, it was being carried, not pressed.
    if (p.ray.position.distanceTo(began.get(p)!) > 0.03) return;
    part = start.on === "part" ? start.part : null;
    stage.pick(part);
    card(h.panel.mesh.visible ? undefined : 34);
  };
  h.each = () => {
    held = held.filter((p) => p.here);
    if (!held.length) return;
    const m = hold.clone().multiply(hands().invert());
    const [at, turn, size] = [new THREE.Vector3(), new THREE.Quaternion(), new THREE.Vector3()];
    m.decompose(at, turn, size);
    if (size.x < radius / 12 || size.x > radius / 0.05) return take();
    h.rig.position.copy(at);
    h.rig.quaternion.copy(turn);
    h.rig.scale.setScalar(size.x);
    h.rig.updateMatrixWorld(true);
  };
  h.name = (i) => (held.length ? null : info.parts[i].name);
  h.stick = (x, y) => {
    if (y) resize(y < 0 ? 1.25 : 0.8);
    else {
      const q = new THREE.Quaternion().setFromAxisAngle(UP, x * -Math.PI / 6);
      h.rig.position.sub(ball.center).applyQuaternion(q).add(ball.center);
      h.rig.quaternion.premultiply(q);
      h.rig.updateMatrixWorld(true);
    }
  };
  h.begin = () => {
    settle(ARM);
    card(34);
  };
  try {
    await h.run();
  } finally {
    delete window.mnemoVr;
    scene.background = null;
    floor.visible = true;
    ground.geometry.dispose();
    ground.material.dispose();
    renderer.shadowMap.needsUpdate = true;
    stage.pick(null);
  }
}
