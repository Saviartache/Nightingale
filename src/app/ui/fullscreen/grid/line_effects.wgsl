struct LineSample {
    phases: vec3f,
    bend: vec3f,
    audio: vec4f,
}

struct Profile {
    center: vec3f,
    spread: vec3f,
    strength: vec3f,
}

fn glitch(row: f32) -> f32 {
    let strip = floor(row / 3.0);
    let time = grid.phases.z * 4.0;
    let noise = hash(vec2f(strip, floor(time)));
    let gate = smoothstep(0.22, 0.47, abs(noise - 0.5));
    let phase = 2.0 * fract(time) - 1.0;
    let envelope = 1.0 - phase * phase;
    return grid.color_fx.w * gate * (noise - 0.5) * envelope * 0.35;
}

fn profile(x: f32, s: LineSample) -> Profile {
    let raw = s.audio.xyz + s.audio.w * vec3f(0.42, 0.28, 0.18);
    let signal = saturate(select(raw, raw * grid.sensitivity, custom));
    var spread = vec3f(0.021, 0.016, 0.012) + signal * vec3f(0.018, 0.013, 0.011);
    var strength = vec3f(0.43, 0.34, 0.29) + signal * 0.82;
    var center = curves(x, s.phases, s.bend);
    if !custom { return Profile(center, spread, strength); }
    if grid.motion_fx.w > 0.0 {
        let twist = sin(x * 15.0 * grid.geometry.z + s.phases.y * 0.62);
        center = mix(center, center.yzx, grid.motion_fx.w * (0.5 + 0.5 * twist));
    }
    let spacing = grid.geometry.y;
    if spacing != 1.0 {
        let axis = dot(center, vec3f(1.0 / 3.0));
        var shift = (center - axis) * (spacing - 1.0);
        if spacing > 1.0 {
            // Preserve crossings and compress excursions near the window edges.
            let room = max(vec3f(0.01), 0.41 - sign(shift) * center);
            shift /= 1.0 + abs(shift) / room;
        }
        center += shift;
    }
    if grid.color_fx.z > 0.0 {
        let hit = grid.color_fx.z * (0.65 * s.audio.w * grid.sensitivity + 0.35 * signal);
        spread *= 1.0 + hit * 1.35;
        strength *= 1.0 + hit * 0.65;
    }
    center *= grid.amplitude;
    spread *= grid.geometry.x * grid.widths;
    let guard = grid.geometry.w;
    if guard > 0.0 {
        // Keep the original bend and width for fine adjustments. Ease only
        // the wider settings into the space reserved around each axis.
        let width = min(spread, grid.room * 0.46);
        let reach = min(grid.room * 0.80, grid.room - 1.15 * width);
        let limited = center * reach * inverseSqrt(reach * reach + center * center);
        center = mix(center, limited, guard);
        spread = mix(spread, width, guard);
    }
    return Profile(grid.axes + center, spread, strength * grid.brightness);
}

// Fade overlapping halos at the two moving midpoints. Keep the standing
// grid, click ripples and the artwork outside this mask.
fn lane_light(y: f32, center: vec3f) -> f32 {
    let span = center.xy - center.yz;
    let distance = abs(2.0 * y - center.xy - center.yz) / max(span, vec2f(0.001));
    let valleys = smoothstep(vec2f(0.0), vec2f(0.06), span)
        * (1.0 - smoothstep(vec2f(0.0), vec2f(0.65), distance));
    return 1.0 - 0.95 * grid.geometry.w * max(valleys.x, valleys.y);
}

// Integrate a fading ribbon between recorded positions. Echo uses only the
// discrete crests at 1x, 2x and 3x delay, leaving visible gaps between repeats.
fn afterimages(p: vec2f, dist: vec3f) -> vec2f {
    var previous = dist;
    let trails = grid.motion_fx.x > 0.0;
    var decay = select(0.69, 1.0, trails);
    var trail = 0.0;
    var echo = 0.0;
    for (var i = select(1u, 0u, trails); i < 4u; i++) {
        let past = profile(p.x, grid.history[i]);
        let d = (p.y - past.center) / past.spread;
        if trails {
            let segment = max(vec3f(0.0), max(min(previous, d), -max(previous, d)));
            let travel = saturate(abs(previous - d));
            trail += decay * dot(exp2(-0.65 * segment * segment) * travel, past.strength);
            previous = d;
        }
        if i > 0u && grid.motion_fx.y > 0.0 {
            echo += decay * dot(exp2(-2.6 * d * d), past.strength);
        }
        decay *= 0.69;
    }
    return vec2f(trail, echo) * grid.motion_fx.xy * vec2f(0.44, 1.05);
}

fn chroma(p: vec2f, dist: vec3f, strength: vec3f, energy: vec2f, ghosts: vec2f) -> vec3f {
    var tint = vec3f(0.0);
    if grid.color_fx.y > 0.0 {
        let angle = 6.0 * p.x + 7.0 * p.y + grid.phases.y * 0.64 - dot(ghosts, vec2f(1.8, 3.8));
        let hue = cos(angle + vec3f(0.0, 4.18879, 2.09440));
        tint = grid.color_fx.y * (0.62 * hue - 0.12);
    }
    if grid.color_fx.x > 0.0 {
        let top = dist + 1.05;
        let bottom = dist - 1.05;
        let separation = dot(exp2(-top * top) - exp2(-bottom * bottom), strength);
        tint += grid.color_fx.x * clamp(separation, -1.0, 1.0) * vec3f(0.85, -0.26, -0.75);
    }
    return tint * saturate(1.4 * energy.x + 0.42 * energy.y);
}

fn embellish(input: Light, lines: Profile, p: vec2f, dist: vec3f, sparkle: f32, seed: f32) -> Light {
    let fx = grid.light_fx;
    let d2 = dist * dist;
    var energy = input.energy;
    if fx.z > 0.0 {
        let edge = abs(dist) - 1.24;
        let outline = dot(exp2(-5.4 * edge * edge), lines.strength);
        energy.x = mix(energy.x, outline + 0.12 * energy.x, fx.z);
    }
    if fx.x > 0.0 {
        // Widen the Gaussian analytically instead of sampling neighboring pixels.
        let haze = dot(exp2(-0.21 * d2), lines.strength);
        energy += fx.x * vec2f(0.52 * haze - 0.66 * energy.x, 0.44 * haze);
    }
    if fx.y > 0.0 {
        let bloom = dot(exp2(-0.052 * d2), lines.strength);
        energy += fx.y * bloom * vec2f(0.31, 0.68);
    }
    if fx.w > 0.0 {
        let stars = smoothstep(0.70, 0.98, seed) * smoothstep(0.73, 1.0, sparkle);
        energy.x += fx.w * stars * 2.8 * saturate(energy.y);
    }
    if grid.motion_fx.z > 0.0 {
        let mirrored = (p.y + lines.center) / lines.spread;
        let reflection = dot(exp2(-mirrored * mirrored), lines.strength);
        energy += grid.motion_fx.z * reflection * vec2f(0.82, 0.64);
    }
    var ghosts = vec2f(0.0);
    if any(grid.motion_fx.xy > vec2f(0.0)) {
        ghosts = afterimages(p, dist);
        energy += (ghosts.x + ghosts.y) * vec2f(1.0, 0.62);
    }
    // Keep contrast at crossings when several layers add light to the same cell.
    let excess = max(energy.x - 0.85, 0.0);
    let gain = saturate(fx.x + fx.y + grid.motion_fx.z + grid.color_fx.z + ghosts.x + ghosts.y);
    energy.x -= gain * (excess - excess / (1.0 + 0.84 * excess));
    let shift = chroma(p, dist, lines.strength, energy, ghosts);
    let blur = fx.x * saturate(max(energy.x, energy.y));
    return Light(energy, vec4f(shift, blur));
}
