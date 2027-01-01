struct View { canvas: vec2<f32>, image: vec2<f32>, crop: vec4<f32>, display: vec4<f32> }
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var smoothing: sampler;

const FRAME = 1.5;
const HANDLE = 4.5;
const ARM = 20.0;
const BAR = 28.0;
const OUTLINE = 1.0;
const LINE = 1.0;
const SMALLEST_GRID = 48.0;

fn box_distance(at: vec2<f32>, low: vec2<f32>, high: vec2<f32>) -> f32 {
    let outside = max(low - at, at - high);
    return max(outside.x, outside.y);
}

fn frame_distance(edge: vec2<f32>) -> f32 {
    let depth = min(edge.x, edge.y);
    return max(-FRAME - depth, depth);
}

fn handle_distance(edge: vec2<f32>, middle: vec2<f32>) -> f32 {
    let out = vec2<f32>(-HANDLE);
    let upright = box_distance(edge, out, vec2<f32>(0.0, ARM));
    let level = box_distance(edge, out, vec2<f32>(ARM, 0.0));
    let side = box_distance(vec2<f32>(edge.x, middle.y), vec2<f32>(-HANDLE, -BAR / 2.0), vec2<f32>(0.0, BAR / 2.0));
    let lid = box_distance(vec2<f32>(middle.x, edge.y), vec2<f32>(-BAR / 2.0, -HANDLE), vec2<f32>(BAR / 2.0, 0.0));
    return min(min(upright, level), min(side, lid));
}

fn third_distance(at: f32, length: f32) -> f32 {
    return min(abs(at - length / 3.0), abs(at - length * 2.0 / 3.0));
}

fn gridded(color: vec3<f32>, at: vec2<f32>, size: vec2<f32>) -> vec3<f32> {
    if (min(size.x, size.y) < SMALLEST_GRID) {
        return color;
    }
    let away = min(third_distance(at.x, size.x), third_distance(at.y, size.y));
    if (away <= LINE / 2.0) {
        return mix(color, vec3<f32>(1.0), 0.4);
    }
    if (away <= LINE) {
        return color * 0.85;
    }
    return color;
}

fn ink(color: vec3<f32>) -> vec4<f32> {
    let linear = pow(color, vec3<f32>(2.2));
    return vec4<f32>(select(color, linear, view.display.y > 0.5), 1.0);
}

@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    var low = view.crop.xy;
    var span = abs(view.crop.zw);
    let cut = view.crop.z < 0.0;
    var from_ = vec2<f32>(0.0);
    var part = vec2<f32>(1.0);
    if (cut) {
        from_ = low;
        part = span;
    }
    let size = view.image * part;
    let cropping = !cut && view.crop.z != 0.0;
    let margin = select(0.0, view.display.z, cropping);
    let room = view.canvas - 2.0 * margin;
    let scale = min(room.x / size.x, room.y / size.y);
    let shown = size * scale;
    let origin = (view.canvas - shown) / 2.0;
    let place = (at.xy - origin) / shown;
    let uv = from_ + place * part;
    let color = textureSampleLevel(picture, smoothing, uv, max(0.0, log2(1.0 / scale)));
    let outside = any(place < vec2<f32>(0.0)) || any(place > vec2<f32>(1.0));
    if (!cropping) {
        return select(vec4<f32>(color.rgb, 1.0), vec4<f32>(0.0), outside);
    }
    let high = low + span;
    let first = (origin + low * shown) / view.display.x;
    let last = (origin + high * shown) / view.display.x;
    let point = at.xy / view.display.x;
    let edge = min(point - first, last - point);
    let handle = handle_distance(edge, point - (first + last) / 2.0);
    let frame = frame_distance(edge);
    let mark = min(handle, frame);
    if (mark <= 0.0) {
        return ink(vec3<f32>(1.0));
    }
    if (mark <= OUTLINE && min(edge.x, edge.y) < 0.0) {
        return ink(vec3<f32>(0.08));
    }
    if (outside) {
        return vec4<f32>(0.0);
    }
    if (!(all(uv >= low) && all(uv <= high))) {
        return vec4<f32>(color.rgb * 0.35, 1.0);
    }
    return vec4<f32>(gridded(color.rgb, point - first, last - first), 1.0);
}
