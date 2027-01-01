struct View { canvas: vec2<f32>, image: vec2<f32>, crop: vec4<f32>, display: vec4<f32> }
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var smoothing: sampler;

const FRAME = 2.0;
const HANDLE = 5.0;
const ARM = 20.0;
const BAR = 28.0;
const OUTLINE = 1.0;

fn box_distance(at: vec2<f32>, low: vec2<f32>, high: vec2<f32>) -> f32 {
    let outside = max(low - at, at - high);
    return max(outside.x, outside.y);
}

fn frame_distance(edge: vec2<f32>) -> f32 {
    let depth = min(edge.x, edge.y);
    return max(-depth, depth - FRAME);
}

fn handle_distance(edge: vec2<f32>, middle: vec2<f32>) -> f32 {
    let upright = box_distance(edge, vec2<f32>(0.0), vec2<f32>(HANDLE, ARM));
    let level = box_distance(edge, vec2<f32>(0.0), vec2<f32>(ARM, HANDLE));
    let side = box_distance(vec2<f32>(edge.x, middle.y), vec2<f32>(0.0, -BAR / 2.0), vec2<f32>(HANDLE, BAR / 2.0));
    let lid = box_distance(vec2<f32>(middle.x, edge.y), vec2<f32>(-BAR / 2.0, 0.0), vec2<f32>(BAR / 2.0, HANDLE));
    return min(min(upright, level), min(side, lid));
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
    let scale = min(view.canvas.x / size.x, view.canvas.y / size.y);
    let shown = size * scale;
    let place = (at.xy - (view.canvas - shown) / 2.0) / shown;
    let uv = from_ + place * part;
    let color = textureSampleLevel(picture, smoothing, uv, 0.0);
    if (any(place < vec2<f32>(0.0)) || any(place > vec2<f32>(1.0))) {
        return vec4<f32>(0.0);
    }
    if (cut || view.crop.z == 0.0) {
        return vec4<f32>(color.rgb, 1.0);
    }
    let high = low + span;
    let origin = (view.canvas - shown) / 2.0;
    let first = origin + low * shown;
    let last = origin + high * shown;
    let point = at.xy / view.display.x;
    let from_low = point - first / view.display.x;
    let from_high = last / view.display.x - point;
    let edge = min(from_low, from_high);
    let middle = point - (first + last) / 2.0 / view.display.x;
    let handle = handle_distance(edge, middle);
    if (handle <= 0.0) {
        return ink(vec3<f32>(1.0, 0.42, 0.1));
    }
    let frame = frame_distance(edge);
    if (frame <= 0.0) {
        return ink(vec3<f32>(1.0));
    }
    if (min(handle, frame) <= OUTLINE) {
        return ink(vec3<f32>(0.08));
    }
    if (!(all(uv >= low) && all(uv <= high))) {
        return vec4<f32>(color.rgb * 0.35, 1.0);
    }
    return vec4<f32>(color.rgb, 1.0);
}
