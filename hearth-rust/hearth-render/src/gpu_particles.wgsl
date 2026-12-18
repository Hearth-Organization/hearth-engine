// Particles on the graphics card (Iron Horizon's spray, mist, steam, smoke and sparks): thousands per emitter,
// simulated here every frame (gravity, air drag, wind, the ground and water planes, and whatever is on screen) and
// drawn as camera-facing sprites lit by the sun and the sky, fading softly where they meet a surface.
// The world is Z-up, in metres.

struct Particle { a: vec4<f32>, b: vec4<f32>, c: vec4<f32> };
// a: position, age (seconds)   b: velocity, life (seconds; age >= life is dead)   c: seed, turn, spin, 0

struct Sim {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    pos_radius: vec4<f32>,
    dir_spread: vec4<f32>,     // direction, cos(spread)
    speed_life: vec4<f32>,     // speed min, max, life min, max
    inherit_gravity: vec4<f32>,// emitter velocity added, gravity (x 9.81 m/s²)
    wind_drag: vec4<f32>,      // wind (m/s) they're carried by, drag (1/s)
    collide: vec4<f32>,        // floor height, water height, bounce, spin (rad/s)
    spawn: vec4<u32>,          // first slot, how many, capacity, seed
    more: vec4<f32>,           // dt, screen width, height, flags (1 screen, 2 die on hit, 4 die on water)
    shift: vec4<f32>,          // how far (0, 0, 0) moved since last frame: alive ones move back by it
};

@group(0) @binding(0) var<uniform> sim: Sim;
@group(0) @binding(1) var<storage, read_write> parts: array<Particle>;
@group(0) @binding(2) var depth_tex: texture_depth_2d;

fn hash(n: u32) -> u32 {
    var x = n;
    x = x ^ (x >> 16u);
    x = x * 0x7feb352du;
    x = x ^ (x >> 15u);
    x = x * 0x846ca68bu;
    x = x ^ (x >> 16u);
    return x;
}

fn rnd(s: ptr<function, u32>) -> f32 {
    *s = hash(*s + 0x9e3779b9u);
    return f32(*s & 0xffffffu) / 16777216.0;
}

// The surface's world position under a screen pixel (from the depth picture).
fn surface_at(px: vec2<i32>) -> vec3<f32> {
    let size = vec2<f32>(sim.more.y, sim.more.z);
    let d = textureLoad(depth_tex, px, 0);
    let uv = (vec2<f32>(px) + 0.5) / size;
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    let w = sim.inv_view_proj * ndc;
    return w.xyz / w.w;
}

@compute @workgroup_size(64)
fn simulate(@builtin(global_invocation_id) gid: vec3<u32>) {
    let cap = sim.spawn.z;
    let i = gid.x;
    if (i >= cap) { return; }
    let dt = sim.more.x;
    var p = parts[i];
    let offset = (i + cap - sim.spawn.x) % cap;
    if (offset < sim.spawn.y) {
        // Born this frame, in this slot (the oldest one): somewhere in the emitter's ball, inside its cone.
        var s = hash(i * 747796405u + sim.spawn.w * 2891336453u);
        let dir = normalize(sim.dir_spread.xyz);
        let side = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(dir.x) > 0.9);
        let t1 = normalize(cross(dir, side));
        let t2 = cross(dir, t1);
        let cz = mix(sim.dir_spread.w, 1.0, rnd(&s));
        let sz = sqrt(max(0.0, 1.0 - cz * cz));
        let phi = rnd(&s) * 6.2831853;
        let out = dir * cz + (t1 * cos(phi) + t2 * sin(phi)) * sz;
        let ball = vec3<f32>(rnd(&s) * 2.0 - 1.0, rnd(&s) * 2.0 - 1.0, rnd(&s) * 2.0 - 1.0) * sim.pos_radius.w;
        let speed = mix(sim.speed_life.x, sim.speed_life.y, rnd(&s));
        let vel = out * speed + sim.inherit_gravity.xyz;
        // spread through the frame, so a fast emitter makes a stream, not clumps
        let early = rnd(&s) * dt;
        p.a = vec4<f32>(sim.pos_radius.xyz + ball + vel * early, early);
        p.b = vec4<f32>(vel, mix(sim.speed_life.z, sim.speed_life.w, rnd(&s)));
        p.c = vec4<f32>(rnd(&s), rnd(&s) * 6.2831853, (rnd(&s) * 2.0 - 1.0) * sim.collide.w, 0.0);
        parts[i] = p;
        return;
    }
    if (p.a.w >= p.b.w) { return; }
    p.a = vec4<f32>(p.a.xyz - sim.shift.xyz, p.a.w);
    if (dt <= 0.0) { parts[i] = p; return; }
    var vel = p.b.xyz;
    vel.z = vel.z - 9.81 * sim.inherit_gravity.w * dt;
    vel = vel + (sim.wind_drag.xyz - vel) * min(sim.wind_drag.w * dt, 1.0);
    let start = p.a.xyz;
    var to = start + vel * dt;
    var age = p.a.w + dt;
    let flags = u32(sim.more.w);
    var hit = false;
    var n = vec3<f32>(0.0, 0.0, 1.0);
    var at = to;
    // The water: spray ends there (it joined the water) or bounces off it.
    if (to.z < sim.collide.y && start.z >= sim.collide.y) {
        if ((flags & 4u) != 0u) { age = p.b.w; }
        hit = true;
        at = vec3<f32>(to.xy, sim.collide.y);
    }
    // The ground plane (off screen too).
    if (to.z < sim.collide.x && start.z >= sim.collide.x - 0.001) {
        hit = true;
        at = vec3<f32>(to.xy, sim.collide.x);
    }
    // Whatever's on screen: rails, the train, rocks, the ground seen close up.
    if (!hit && (flags & 1u) != 0u) {
        let clip = sim.view_proj * vec4<f32>(to, 1.0);
        if (clip.w > 0.0) {
            let ndc = clip.xyz / clip.w;
            if (abs(ndc.x) < 0.999 && abs(ndc.y) < 0.999 && ndc.z > 0.0 && ndc.z < 1.0) {
                let size = vec2<f32>(sim.more.y, sim.more.z);
                let px = vec2<i32>(vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * size);
                let d = textureLoad(depth_tex, px, 0);
                if (ndc.z > d && d < 1.0) {
                    let surf = surface_at(px);
                    // only a thin skin behind the surface counts (not everything hidden behind a wall)
                    let thick = 0.25 + length(vel) * dt * 2.0;
                    if (distance(surf, to) < thick) {
                        let maxp = vec2<i32>(size) - 2;
                        let pc = clamp(px, vec2<i32>(1), maxp);
                        let dx = surface_at(pc + vec2<i32>(1, 0)) - surface_at(pc - vec2<i32>(1, 0));
                        let dy = surface_at(pc + vec2<i32>(0, 1)) - surface_at(pc - vec2<i32>(0, 1));
                        var nn = normalize(cross(dx, dy));
                        if (dot(nn, vel) > 0.0) { nn = -nn; }
                        n = nn;
                        hit = true;
                        at = surf;
                    }
                }
            }
        }
    }
    if (hit) {
        if ((flags & 2u) != 0u) {
            age = p.b.w;
        } else {
            let vn = dot(vel, n);
            if (vn < 0.0) {
                let tangent = vel - n * vn;
                vel = tangent * 0.8 - n * vn * sim.collide.z;
            }
            to = at + n * 0.01;
        }
    }
    p.a = vec4<f32>(to, age);
    p.b = vec4<f32>(vel, p.b.w);
    p.c.y = p.c.y + p.c.z * dt;
    parts[i] = p;
}

// ------------------------------------------------------------------ drawing
struct Look {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    eye: vec4<f32>,          // eye, soft (metres)
    sun_dir: vec4<f32>,      // towards the sun, lit (1/0)
    sun_color: vec4<f32>,
    ambient: vec4<f32>,      // ambient, round dots (1/0)
    size: vec4<f32>,         // size at birth, at death, screen width, height
    color_start: vec4<f32>,
    color_end: vec4<f32>,
    sun_view_proj: mat4x4<f32>,
    shadow: vec4<f32>,       // in the sun's shadow (1/0), bias
};

@group(0) @binding(0) var<uniform> look: Look;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var scene_depth: texture_depth_2d;
@group(0) @binding(4) var sun_shadow: texture_depth_2d;
@group(0) @binding(5) var shadow_cmp: sampler_comparison;

struct Inst { @location(0) a: vec4<f32>, @location(1) b: vec4<f32>, @location(2) c: vec4<f32> };
struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) corner: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) world: vec3<f32>,
    @location(3) shade: f32,
};

@vertex
fn vs_draw(@builtin(vertex_index) vi: u32, p: Inst) -> Out {
    var o: Out;
    if (p.a.w >= p.b.w) {
        // dead: off screen
        o.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        return o;
    }
    var corners = array<vec2<f32>, 6>(vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
    let c = corners[vi];
    let t = clamp(p.a.w / max(p.b.w, 0.0001), 0.0, 1.0);
    let s = sin(p.c.y);
    let k = cos(p.c.y);
    let r = vec2<f32>(c.x * k - c.y * s, c.x * s + c.y * k);
    let size = mix(look.size.x, look.size.y, t);
    let world = p.a.xyz + (look.right.xyz * r.x + look.up.xyz * r.y) * size * 0.5;
    o.clip = look.view_proj * vec4<f32>(world, 1.0);
    o.corner = c;
    o.color = mix(look.color_start, look.color_end, t);
    o.world = world;
    // In the sun's shadow (one look at the shadow map for the particle's middle: a puff is soft anyway).
    o.shade = 1.0;
    if (look.shadow.x > 0.5) {
        let q = look.sun_view_proj * vec4<f32>(p.a.xyz, 1.0);
        let n = q.xyz / q.w;
        let uv = vec2<f32>(n.x * 0.5 + 0.5, 0.5 - n.y * 0.5);
        if (uv.x >= 0.0 && uv.x <= 1.0 && uv.y >= 0.0 && uv.y <= 1.0 && n.z <= 1.0) {
            o.shade = textureSampleCompareLevel(sun_shadow, shadow_cmp, uv, n.z - look.shadow.y);
        }
    }
    return o;
}

@fragment
fn fs_draw(i: Out) -> @location(0) vec4<f32> {
    let t = textureSample(tex, samp, i.corner * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5));
    var a = i.color.a * t.a;
    let d2 = dot(i.corner, i.corner);
    if (look.ambient.w > 0.5) {
        let d = sqrt(d2);
        a = a * clamp(1.0 - d, 0.0, 1.0) * clamp(1.0 - d, 0.0, 1.0) * 1.6;
    }
    // Soft where it meets a surface: no hard line where steam touches the ground or spray the water.
    if (look.eye.w > 0.0) {
        let px = vec2<i32>(i.clip.xy);
        let d = textureLoad(scene_depth, px, 0);
        let uv = i.clip.xy / look.size.zw;
        let w = look.inv_view_proj * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
        let behind = distance(w.xyz / w.w, look.eye.xyz) - distance(i.world, look.eye.xyz);
        a = a * clamp(behind / look.eye.w, 0.0, 1.0);
    }
    var rgb = i.color.rgb * t.rgb;
    if (look.sun_dir.w > 0.5) {
        // a puff is round: its own little sphere's light from the sun, plus the sky's
        let fwd = normalize(cross(look.up.xyz, look.right.xyz));
        let n = normalize(look.right.xyz * i.corner.x + look.up.xyz * i.corner.y - fwd * sqrt(max(0.0, 1.0 - d2)));
        let sun = (max(dot(n, look.sun_dir.xyz), 0.0) * 0.65 + 0.35) * (0.15 + 0.85 * i.shade);
        rgb = rgb * (look.ambient.rgb + look.sun_color.rgb * sun);
    }
    let alpha = clamp(a, 0.0, 1.0);
    return vec4<f32>(rgb * alpha, alpha);
}
