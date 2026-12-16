override custom: bool = false;

struct Grid {
    size: vec2f,
    pitch: f32,
    pixel: f32,
    glow: f32,
    scale: f32,
    linear: f32,
    radius: f32,
    phases: vec3f,
    queue: f32,
    bend: vec3f,
    count: f32,
    audio: vec4f, // bass, midrange, treble, attack
    accent: vec4f,
    album: vec4f, // top left, logical side, layer count
    fade: f32,
    effects: f32,
    layers: array<vec4f, 3>, // texture side, index, early and late weights
    ripples: array<vec4f, 8>, // center, radius, amplitude
    light_fx: vec4f, // blur, bloom, outline, sparkle
    motion_fx: vec4f, // trails, echo, mirror, twist
    color_fx: vec4f, // prism, spectrum, pulse, glitch
    geometry: vec4f, // thickness, bend spread, detail, separation strength
    axes: vec3f,
    room: vec3f,
    widths: vec3f,
    amplitude: vec3f,
    detail: vec3f,
    brightness: vec3f,
    sensitivity: vec3f,
    history: array<LineSample, 4>,
}

@group(0) @binding(0) var<uniform> grid: Grid;
@group(0) @binding(1) var art: texture_2d_array<f32>;

struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) point: vec2f,
    @location(1) offset: vec2f,
    @location(2) @interpolate(flat) light: f32,
    @location(3) aura: f32,
    @location(4) @interpolate(flat) cover: vec4f,
    @location(5) @interpolate(flat) opacity: f32,
    @location(6) @interpolate(flat) style: vec4f,
}

fn hash(cell: vec2f) -> f32 {
    var p = fract(cell.xyx * vec3f(0.1031, 0.1030, 0.0973));
    p += dot(p, p.yzx + 33.33);
    return fract((p.x + p.y) * p.z);
}

// A single crest with a trailing depression. Sum signed displacements
// before shading so a trough can cancel an intersecting crest.
fn displacement(point: vec2f) -> f32 {
    var height = 0.0;
    let width = max(grid.pitch * 1.4, 9.0);
    for (var i = 0u; i < u32(grid.count); i++) {
        let ring = grid.ripples[i];
        let s = (distance(point, ring.xy) - ring.z) / width;
        if abs(s) < 5.0 {
            let trough = s + 1.65;
            height += ring.w * (exp2(-s * s) - 0.62 * exp2(-trough * trough));
        }
    }
    return height;
}

fn curves(x: f32, t: vec3f, amplitude: vec3f) -> vec3f {
    let u = select(vec3f(x), x * grid.geometry.z * grid.detail, custom);
    let bend = sin(u.x * 6.8 - t.x * 0.56 + 0.7 * sin(u.x * 5.0 + t.x * 0.31));
    let swell = sin(u.y * 9.0 + t.y * 0.73 + 1.4);
    let treble = sin(u.z * 11.4 - t.z * 0.92 + 2.7 + 0.32 * swell);
    let span = vec3f(0.10, 0.082, 0.065) + vec3f(0.096, 0.078, 0.062) * amplitude;
    return vec3f(
        -0.19 * x - span.x * bend - 0.025 * swell + 0.032,
         0.13 * x + span.y * swell + 0.055 * bend,
        -0.08 * x + span.z * treble - 0.044 * swell - 0.056
    );
}

struct Light {
    energy: vec2f,
    style: vec4f, // tint shift and softness of the lines only
}

fn intensity(center: vec2f, cell: vec2f) -> Light {
    let p = center / grid.size - 0.5;
    let shift = (1.0 - grid.fade) * min(0.08, 60.0 / grid.size.y);
    let y = p.y + shift * select(1.0, 1.0 - grid.geometry.w, custom);
    var x = p.x;
    if custom && grid.color_fx.w > 0.0 { x += glitch(cell.y); }
    let lines = profile(x, LineSample(grid.phases, grid.bend, grid.audio));
    let dist = (y - lines.center) / lines.spread;
    let core = dot(exp2(-dist * dist), lines.strength);
    let soft = dot(exp2(-0.10 * dist * dist), lines.strength);
    let shade = 1.0 - grid.queue * 0.86 * smoothstep(-0.16, 0.02, p.x);
    let contrast = select(1.0, 0.20, grid.size.y < 330.0);
    let seed = hash(cell);
    let phase = seed * 31.0 + (0.45 + seed) * grid.phases.y;
    let sparkle = 0.5 + 0.5 * sin(phase);
    let scatter = 0.22 + 0.58 * seed + 0.32 * sparkle;
    let base = 0.045 + 0.055 * seed;
    var light = Light(vec2f(core * 0.79 + soft * (0.14 + 0.17 * sparkle), soft), vec4f(0.0));
    if custom && grid.effects > 0.0 {
        light = embellish(light, lines, vec2f(x, y), dist, sparkle, seed);
    }
    if custom && grid.geometry.w > 0.0 {
        light.energy *= lane_light(y, lines.center);
    }
    let ring = displacement(center);
    let pixels = scatter * light.energy.x + ring * (0.84 + 0.4 * seed);
    light.energy = saturate(vec2f(base, 0.0) + vec2f(pixels, light.energy.y + ring) * shade * contrast);
    return light;
}

fn neighbor_light(texel: vec2i, layer: i32) -> f32 {
    let c = textureLoad(art, texel, layer, 0);
    return c.a * dot(c.rgb, vec3f(0.2126, 0.7152, 0.0722));
}

fn thumbnail(uv: vec2f, layer: vec4f, light: f32) -> vec4f {
    let side = layer.x;
    let texel = min(floor(uv * side), vec2f(side - 1.0));
    let color = textureLoad(art, vec2i(texel), i32(layer.y), 0);
    // Luma alone would mistake saturated blues and reds for shadows.
    let peak = max(color.r, max(color.g, color.b));
    let luma = dot(color.rgb, vec3f(0.2126, 0.7152, 0.0722));
    let value = mix(luma, peak, 0.75);
    var priority = smoothstep(0.05, 0.38 + 0.26 * light, value);

    // Keep fine dark features silhouetted against the restored highlights.
    // Broad shadows still transmit the music.
    let radius = dot(uv - 0.5, uv - 0.5);
    if side >= 16.0 && radius < 0.10 && priority < 1.0 {
        let p = vec2i(texel);
        let index = i32(layer.y);
        let step = vec2i(max(1, i32(round(side * 0.045))), 0);
        let horizontal = max(neighbor_light(p - step, index), neighbor_light(p + step, index));
        let vertical = max(neighbor_light(p - step.yx, index), neighbor_light(p + step.yx, index));
        let detail = smoothstep(0.08, 0.48, max(horizontal, vertical) - luma);
        priority = max(priority, 0.94 * detail * (1.0 - smoothstep(0.025, 0.10, radius)));
    }

    // Light the original hue, lifting midtones while reserving headroom for white.
    let neutral = min(color.r, min(color.g, color.b));
    let exposure = mix(0.88 - 0.19 * neutral, 1.0, light) + 0.46 * (1.0 - peak);
    return vec4f(color.rgb * exposure, color.a * priority);
}

fn artwork(center: vec2f, cell: vec2f, energy: vec2f) -> vec4f {
    let offset = center - grid.album.xy;
    let edge = min(offset, grid.album.z - offset);
    if grid.album.w < 1.0 || min(edge.x, edge.y) < 0.0 { return vec4f(0.0); }
    let uv = offset / grid.album.z;
    let light = dot(energy, vec2f(0.8, 0.2));
    var color: vec4f;
    if grid.album.w == 1.0 && grid.layers[0].w == 1.0 && grid.layers[0].z == 1.0 {
        color = thumbnail(uv, grid.layers[0], light);
    } else {
        // Fixed delays let neighboring cells change in soft clusters.
        let cluster = sin(cell.x * 0.31 + sin(cell.y * 0.44)) * cos(cell.y * 0.27);
        let delay = 0.2 + 0.2 * cluster + 0.6 * hash(cell);
        // Weight the lit pixels by visible area, preserving holes in each mask.
        for (var i = 0u; i < u32(grid.album.w); i++) {
            let layer = grid.layers[i];
            let pixel = thumbnail(uv, layer, light);
            let weight = mix(layer.z, layer.w, delay);
            color += vec4f(pixel.rgb, 1.0) * (pixel.a * weight);
        }
        color = vec4f(color.rgb / max(color.a, 0.00001), color.a);
    }
    let feather = clamp(grid.album.z * 0.06, grid.pitch * 1.5, grid.pitch * 5.0);
    color.a *= smoothstep(0.0, feather, min(edge.x, edge.y));
    return color;
}

@vertex
fn vs_main(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> Vertex {
    let count = ceil(grid.size / grid.pitch);
    let columns = u32(count.x);
    let cell = vec2f(f32(index % columns), f32(index / columns));
    let corner = vec2f(f32(vertex & 1u), f32((vertex >> 1u) & 1u));
    let origin = 0.5 * (grid.size - count * grid.pitch);
    let center = origin + (cell + 0.5) * grid.pitch;
    let point = origin + (cell + corner) * grid.pitch;
    var out: Vertex;
    out.position = vec4f((point / grid.size - 0.5) * vec2f(2.0, -2.0), 0.0, 1.0);
    out.point = point;
    out.offset = point - center;
    let light = intensity(center, cell);
    out.light = light.energy.x;
    out.aura = light.energy.y;
    out.style = light.style;
    out.cover = artwork(center, cell, light.energy);
    out.opacity = select(0.975, grid.fade, vertex >= 4u);
    return out;
}

@fragment
fn fs_main(in: Vertex) -> @location(0) vec4f {
    // Snap square edges to physical pixels even at fractional display scales.
    let pixel = grid.pixel * grid.scale;
    let start = floor(in.position.xy - in.offset * grid.scale - 0.5 * pixel + 0.501);
    let square = select(0.0, 1.0, all(abs(in.position.xy - start - 0.5 * pixel) < vec2f(0.5 * pixel)));
    let halo = saturate(1.0 - dot(in.offset, in.offset) * 4.0 / (grid.pitch * grid.pitch));
    let light = in.light;
    let glow = grid.glow * light * light * halo * halo;
    let hue = grid.accent.rgb;
    let weight = grid.accent.a;
    let base = mix(vec3f(0.016, 0.028, 0.050), 0.014 + 0.045 * hue, weight);
    let ambient = mix(vec3f(0.041, 0.076, 0.122), 0.012 + 0.125 * hue, weight);
    let shadow = mix(vec3f(0.44, 0.68, 0.95), 0.16 + 0.82 * hue, weight);
    let highlight = mix(vec3f(0.98, 1.0, 1.0), 0.79 + 0.21 * hue, weight);
    let tint = mix(shadow, highlight, light);
    var background = ambient * grid.glow * in.aura + tint * (square * light + 0.36 * glow);
    if custom && (grid.light_fx.x > 0.0 || any(grid.color_fx.xy > vec2f(0.0))) {
        if in.style.w > 0.0 {
            let diffuse = light * (0.08 + 0.65 * halo * halo);
            background += tint * in.style.w * (diffuse - square * light);
        }
        let peak = max(background.r, max(background.g, background.b));
        background = max(vec3f(0.0), background + peak * in.style.rgb);
    }
    let bloom = grid.glow * (0.055 + (0.16 + 0.38 * light) * halo * halo);
    let halo_color = in.cover.rgb * bloom + 0.38 * background;
    let surface = mix(in.cover.rgb, vec3f(1.0), 0.09 * saturate(background));
    let lit = mix(halo_color, surface, square);
    let rgb = base + mix(background, lit, in.cover.a);
    let corner = vec2f(abs(in.point.x - grid.size.x * 0.5) - grid.size.x * 0.5, in.point.y - grid.size.y);
    let arc = length(max(corner + grid.radius, vec2f(0.0)));
    let alpha = saturate((grid.radius - arc) * grid.scale + 0.5);
    // Iced's sRGB render target expects linear light.
    let linear = rgb * (rgb * (rgb * 0.305306 + 0.682171) + 0.012523);
    let coverage = select(1.0, alpha, grid.radius > 0.0) * in.opacity;
    return vec4f(mix(rgb, linear, grid.linear), coverage);
}
