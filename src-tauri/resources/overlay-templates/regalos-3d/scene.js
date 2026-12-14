// Escena 3D de «Lluvia de regalos 3D»: recibe pedidos de index.html ({ count, color }) por window.Hive3D y hace
// caer esa cantidad de piezas, que rebotan en el borde de abajo y desaparecen pasado su tiempo.
//
// Escala: la cámara se coloca para que 1 unidad = 1 píxel en el plano z = 0, así los tamaños de los ajustes son píxeles.
// Rendimiento: solo se dibuja mientras hay piezas; sin piezas el bucle se para y OBS no gasta GPU.

import * as THREE from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";

const GRAVITY = 2200; // px/s²
const BOUNCE = 0.45; // velocidad que conserva al rebotar
const STAGGER = 0.05; // segundos entre piezas de un mismo regalo
const SHRINK = 0.5; // segundos que tarda en desaparecer
const FOV = 35;

const bridge = window.Hive3D;
const canvas = document.getElementById("scene");

let renderer;
try {
  renderer = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: true });
} catch (err) {
  // Sin WebGL (aceleración por hardware desactivada en OBS): el overlay sigue mostrando los nombres.
  console.warn("HiveBuzz 3D: WebGL no disponible", err);
}

if (renderer) {
  renderer.setPixelRatio(1); // en 1080p no hace falta más y ahorra GPU mientras se emite
  renderer.setClearColor(0x000000, 0);

  const scene = new THREE.Scene();
  scene.add(new THREE.HemisphereLight(0xffffff, 0x44445a, 2.2));
  const sun = new THREE.DirectionalLight(0xffffff, 2.6);
  sun.position.set(400, 900, 1000);
  scene.add(sun);

  const camera = new THREE.PerspectiveCamera(FOV, 1, 1, 10000);
  let W = 0;
  let H = 0;
  function resize() {
    W = window.innerWidth || 1;
    H = window.innerHeight || 1;
    renderer.setSize(W, H, false);
    camera.aspect = W / H;
    camera.position.z = H / 2 / Math.tan(THREE.MathUtils.degToRad(FOV / 2));
    camera.far = camera.position.z * 4;
    camera.updateProjectionMatrix();
    renderer.render(scene, camera);
  }
  window.addEventListener("resize", resize);
  resize();

  // ---- Pieza: hexágono de miel o el modelo del usuario, de tamaño 1 (se escala al de los ajustes) ----

  const hexagon = new THREE.CylinderGeometry(0.5, 0.5, 0.24, 6).rotateX(Math.PI / 2);
  const materials = new Map();
  function material(color) {
    if (!materials.has(color)) {
      materials.set(color, new THREE.MeshStandardMaterial({ color, metalness: 0.35, roughness: 0.35 }));
    }
    return materials.get(color);
  }

  let model = null;
  let modelKey = "";
  function loadModel(cfg) {
    const key = cfg.model || "";
    if (key === modelKey) return;
    modelKey = key;
    model = null;
    const url = HB.asset(key);
    if (!url) return;
    new GLTFLoader().load(
      url,
      (gltf) => {
        if (modelKey !== key) return; // cambió el ajuste mientras cargaba
        const root = gltf.scene;
        const box = new THREE.Box3().setFromObject(root);
        const size = box.getSize(new THREE.Vector3());
        root.position.sub(box.getCenter(new THREE.Vector3()));
        const unit = new THREE.Group();
        unit.add(root);
        unit.scale.setScalar(1 / (Math.max(size.x, size.y, size.z) || 1));
        model = unit;
      },
      undefined,
      (err) => console.warn("HiveBuzz 3D: no se pudo cargar el modelo; se usa el hexágono", err),
    );
  }

  function makeObject(color) {
    if (model) {
      const holder = new THREE.Group();
      holder.add(model.clone());
      return holder;
    }
    return new THREE.Mesh(hexagon, material(color));
  }

  // ---- Física sencilla: caída, rebote abajo y en los lados, giro que se frena al rebotar ----

  const pieces = [];
  const waiting = []; // piezas pedidas que todavía no han salido (se escalonan)
  let now = 0;
  let last = 0;
  let running = false;

  function spawn({ color }) {
    const cfg = bridge.cfg;
    const size = cfg.size;
    while (pieces.length >= cfg.maxPieces) scene.remove(pieces.shift().obj);
    const obj = makeObject(color);
    obj.scale.setScalar(size);
    obj.rotation.set(Math.random() * Math.PI, Math.random() * Math.PI, 0);
    scene.add(obj);
    pieces.push({
      obj,
      size,
      x: (Math.random() - 0.5) * (W - size),
      y: H / 2 + size,
      z: (Math.random() - 0.5) * size * 2,
      vx: (Math.random() - 0.5) * 240,
      vy: -Math.random() * 300,
      spin: new THREE.Vector3(Math.random() - 0.5, Math.random() - 0.5, Math.random() - 0.5).multiplyScalar(8),
      age: 0,
      life: cfg.lifetime,
    });
  }

  function step(dt) {
    for (let i = waiting.length - 1; i >= 0; i--) {
      if (waiting[i].at <= now) spawn(waiting.splice(i, 1)[0]);
    }
    for (let i = pieces.length - 1; i >= 0; i--) {
      const p = pieces[i];
      p.age += dt;
      p.vy -= GRAVITY * dt;
      p.x += p.vx * dt;
      p.y += p.vy * dt;
      const floor = -H / 2 + p.size / 2;
      if (p.y < floor) {
        p.y = floor;
        p.vy = Math.abs(p.vy) < 80 ? 0 : -p.vy * BOUNCE;
        p.vx *= 0.7;
        p.spin.multiplyScalar(0.6);
      }
      const side = W / 2 - p.size / 2;
      if (Math.abs(p.x) > side) {
        p.x = Math.sign(p.x) * side;
        p.vx = -p.vx * BOUNCE;
      }
      p.obj.position.set(p.x, p.y, p.z);
      p.obj.rotation.x += p.spin.x * dt;
      p.obj.rotation.y += p.spin.y * dt;
      p.obj.rotation.z += p.spin.z * dt;
      if (p.age > p.life) {
        const k = 1 - (p.age - p.life) / SHRINK;
        if (k <= 0) {
          scene.remove(p.obj);
          pieces.splice(i, 1);
        } else {
          p.obj.scale.setScalar(p.size * k);
        }
      }
    }
  }

  function tick(t) {
    const dt = last ? Math.min((t - last) / 1000, 0.05) : 0;
    last = t;
    now += dt;
    step(dt);
    renderer.render(scene, camera);
    if (!pieces.length && !waiting.length) {
      renderer.setAnimationLoop(null);
      running = false;
    }
  }

  function drop(req) {
    const cfg = bridge.cfg;
    for (let i = 0; i < req.count; i++) waiting.push({ at: now + i * STAGGER, color: req.color });
    // Un regalo enorme no llena la cola por encima de lo que cabe en pantalla.
    if (waiting.length > cfg.maxPieces) waiting.splice(0, waiting.length - cfg.maxPieces);
    if (!running) {
      running = true;
      last = 0;
      renderer.setAnimationLoop(tick);
    }
  }

  bridge.configured = loadModel;
  loadModel(bridge.cfg);
  bridge.drop = drop;
  bridge.pending.splice(0).forEach(drop);
}
